//! Fake peers: the room's host as niketsu was before it kept a line to the
//! relay, one whose answers lead nowhere, and a relay as niketsu's was
//! before it kept lines.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::StreamExt;
use libp2p::Multiaddr;
use libp2p::swarm::SwarmEvent;
use niketsu_protocol::punch::{FromIntroducer, LINE_PROTOCOL, MESSAGE_MAXIMUM, ToIntroducer};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, frame};
use tokio::task::JoinHandle;

use crate::wait::PATIENCE;

/// In a module of its own for the `allow`: what the derive makes of the
/// streams, which have no events, rustc reports as unreachable.
#[allow(unreachable_code)]
mod older {
    use super::*;

    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct OlderBehaviour {
        pub(super) identify: libp2p::identify::Behaviour,
        pub(super) ping: libp2p::ping::Behaviour,
        pub(super) auth: libp2p::request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
        pub(super) lines: libp2p_stream::Behaviour,
    }
}
use older::{OlderBehaviour, OlderBehaviourEvent};

/// Opens the room at the relay, but keeps no line to it: nobody can meet
/// it.
pub struct OlderHost(JoinHandle<()>);

impl OlderHost {
    pub(crate) async fn open(relay: SocketAddr) -> Self {
        Self(fake_host(relay, None).await)
    }
}

/// Keeps a line to the relay, and answers an offer to meet over WebRTC with
/// a certificate that is not its own: the dial fails.
pub struct MisleadingHost {
    task: JoinHandle<()>,
    offers: Arc<AtomicUsize>,
}

impl MisleadingHost {
    pub(crate) async fn open(relay: SocketAddr) -> Self {
        let offers = Arc::new(AtomicUsize::new(0));
        let task = fake_host(relay, Some(offers.clone())).await;
        Self { task, offers }
    }

    /// How many offers it was made.
    pub fn offers(&self) -> usize {
        self.offers.load(Ordering::Relaxed)
    }
}

impl Drop for MisleadingHost {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// With `offers`, it keeps a line, and counts the offers it answers.
async fn fake_host(relay: SocketAddr, offers: Option<Arc<AtomicUsize>>) -> JoinHandle<()> {
    let (webrtc, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());
    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
        .with_other_transport(|key| {
            use libp2p::core::Transport as _;
            Ok(webrtc
                .upgrade(libp2p::core::upgrade::Version::V1Lazy)
                .authenticate(libp2p::noise::Config::new(key)?)
                .multiplex(libp2p::yamux::Config::default()))
        })
        .unwrap()
        .with_behaviour(|key| OlderBehaviour {
            identify: libp2p::identify::Behaviour::new(libp2p::identify::Config::new(
                "/niketsu-identify/1".into(),
                key.public(),
            )),
            ping: libp2p::ping::Behaviour::default(),
            auth: libp2p::request_response::cbor::Behaviour::new(
                [(
                    libp2p::StreamProtocol::new(AUTH_PROTOCOL),
                    libp2p::request_response::ProtocolSupport::Outbound,
                )],
                Default::default(),
            ),
            lines: libp2p_stream::Behaviour::new(),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    let mut lines = swarm.behaviour().lines.new_control();
    let mut line = None;
    let relay: Multiaddr = format!("/ip4/{}/udp/{}/quic-v1", relay.ip(), relay.port())
        .parse()
        .unwrap();
    swarm.dial(relay).unwrap();
    let mut asked = false;
    let opened = async {
        loop {
            match swarm.select_next_some().await {
                SwarmEvent::Behaviour(OlderBehaviourEvent::Identify(
                    libp2p::identify::Event::Received { peer_id, .. },
                )) if !asked => {
                    asked = true;
                    if offers.is_some() {
                        // a line before the room, as niketsu opens it
                        let protocol = libp2p::StreamProtocol::new(LINE_PROTOCOL);
                        let open = lines.open_stream(peer_id, protocol);
                        let mut open = std::pin::pin!(open);
                        let opened = loop {
                            tokio::select! {
                                opened = &mut open => break opened,
                                _ = swarm.select_next_some() => {}
                            }
                        };
                        line = Some(opened.expect("the relay took no line"));
                    }
                    let request = AuthRequest {
                        room: "e2e".into(),
                        password: sha256::digest("secret"),
                    };
                    swarm.behaviour_mut().auth.send_request(&peer_id, request);
                }
                // the room is open
                SwarmEvent::Behaviour(OlderBehaviourEvent::Auth(
                    libp2p::request_response::Event::Message { .. },
                )) => return,
                _ => {}
            }
        }
    };
    tokio::time::timeout(PATIENCE, opened)
        .await
        .expect("the fake host never opened its room");
    tokio::spawn(async move {
        let polled = async {
            loop {
                swarm.select_next_some().await;
            }
        };
        let answering = async {
            let Some((mut line, offers)) = line.zip(offers) else {
                return std::future::pending().await;
            };
            while let Ok(heard) = frame::read::<FromIntroducer>(&mut line, MESSAGE_MAXIMUM).await {
                let FromIntroducer::Offered { peer, offer } = heard else {
                    continue;
                };
                offers.fetch_add(1, Ordering::Relaxed);
                let Ok(mut answer) = control.answer_description(&offer).await else {
                    continue;
                };
                // another certificate's
                answer.fingerprint[0] ^= 1;
                let msg = ToIntroducer::Answer { peer, answer };
                frame::write(&mut line, &msg, MESSAGE_MAXIMUM).await.ok();
            }
        };
        tokio::join!(polled, answering);
    })
}

impl Drop for OlderHost {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// In a module of its own for the `allow`, as [`older`].
#[allow(unreachable_code)]
mod older_relay {
    use super::*;

    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct OlderRelayBehaviour {
        pub(super) identify: libp2p::identify::Behaviour,
        pub(super) ping: libp2p::ping::Behaviour,
        pub(super) auth: libp2p::request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
    }
}
use older_relay::{OlderRelayBehaviour, OlderRelayBehaviourEvent};

/// A relay that lets everyone into every room, as the host, and keeps no
/// line, on QUIC at `port` of loopback.
pub(crate) fn older_relay(port: u16) -> JoinHandle<()> {
    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
        .with_behaviour(|key| OlderRelayBehaviour {
            identify: libp2p::identify::Behaviour::new(libp2p::identify::Config::new(
                "/identify/1".into(),
                key.public(),
            )),
            ping: libp2p::ping::Behaviour::default(),
            auth: libp2p::request_response::cbor::Behaviour::new(
                [(
                    libp2p::StreamProtocol::new(AUTH_PROTOCOL),
                    libp2p::request_response::ProtocolSupport::Inbound,
                )],
                Default::default(),
            ),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    let at = format!("/ip4/127.0.0.1/udp/{port}/quic-v1")
        .parse()
        .unwrap();
    swarm.listen_on(at).unwrap();
    tokio::spawn(async move {
        loop {
            let SwarmEvent::Behaviour(OlderRelayBehaviourEvent::Auth(
                libp2p::request_response::Event::Message {
                    message: libp2p::request_response::Message::Request { channel, .. },
                    ..
                },
            )) = swarm.select_next_some().await
            else {
                continue;
            };
            let granted = AuthResponse {
                status: niketsu_protocol::AuthStatus::Ok,
                peer_id: None,
                stun_port: None,
            };
            swarm
                .behaviour_mut()
                .auth
                .send_response(channel, granted)
                .ok();
        }
    })
}
