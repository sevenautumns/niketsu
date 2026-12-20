//! Fake hosts: the room's host as niketsu was before it kept a line to the
//! relay and met browsers, and one whose answers lead nowhere.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::StreamExt;
use libp2p::Multiaddr;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::SwarmEvent;
use niketsu_protocol::punch::LINE_PROTOCOL;
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse};
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::JoinHandle;

use crate::wait::PATIENCE;

/// An offer to meet over WebRTC as it goes over the circuit.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Offer {
    /// The member tag, which this host does not check.
    #[serde(rename = "tag")]
    _tag: String,
    msg: String,
}

type Meet = libp2p::request_response::cbor::Behaviour<Offer, Result<String, String>>;

/// In a module of its own for the `allow`: what the derive makes of a
/// relay client rustc reports as unreachable.
#[allow(unreachable_code)]
mod older {
    use super::*;

    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct OlderBehaviour {
        pub(super) relay_client: libp2p::relay::client::Behaviour,
        pub(super) identify: libp2p::identify::Behaviour,
        pub(super) ping: libp2p::ping::Behaviour,
        pub(super) auth: libp2p::request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
        pub(super) meet: libp2p::swarm::behaviour::toggle::Toggle<Meet>,
        pub(super) lines: libp2p_stream::Behaviour,
    }
}
use older::{OlderBehaviour, OlderBehaviourEvent};

/// Opens the room at the relay and waits on its circuit, but keeps no line
/// to the relay and speaks none of what a browser needs to reach it.
pub struct OlderHost(JoinHandle<()>);

impl OlderHost {
    pub(crate) async fn open(relay: SocketAddr) -> Self {
        Self(fake_host(relay, None).await)
    }
}

/// Keeps a line to the relay, and answers an offer to meet over WebRTC with
/// a certificate that is not its own: the dial fails while the circuit is
/// still open.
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

/// The same answer, with another certificate's fingerprint.
fn mislead(answer: &str) -> String {
    let (before, after) = answer
        .split_once("a=fingerprint:sha-256 ")
        .expect("an answer has a fingerprint");
    let first = match &after[..2] {
        "00" => "01",
        _ => "00",
    };
    format!("{before}a=fingerprint:sha-256 {first}{}", &after[2..])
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
        .with_relay_client(libp2p::noise::Config::new, libp2p::yamux::Config::default)
        .unwrap()
        .with_behaviour(|key, relay_client| OlderBehaviour {
            relay_client,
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
            meet: offers
                .is_some()
                .then(|| {
                    Meet::new(
                        [(
                            libp2p::StreamProtocol::new("/niketsu-webrtc/1"),
                            libp2p::request_response::ProtocolSupport::Full,
                        )],
                        Default::default(),
                    )
                })
                .into(),
            lines: libp2p_stream::Behaviour::new(),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    let mut lines = swarm.behaviour().lines.new_control();
    let keeps_line = offers.is_some();
    let mut line = None;
    let relay: Multiaddr = format!("/ip4/{}/udp/{}/quic-v1", relay.ip(), relay.port())
        .parse()
        .unwrap();
    swarm.dial(relay.clone()).unwrap();
    let mut asked = false;
    let opened = async {
        loop {
            match swarm.select_next_some().await {
                SwarmEvent::Behaviour(OlderBehaviourEvent::Identify(
                    libp2p::identify::Event::Received { peer_id, .. },
                )) if !asked => {
                    asked = true;
                    if keeps_line {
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
                SwarmEvent::Behaviour(OlderBehaviourEvent::Auth(
                    libp2p::request_response::Event::Message { peer, .. },
                )) => {
                    let circuit = relay.clone().with(Protocol::P2p(peer));
                    swarm.listen_on(circuit.with(Protocol::P2pCircuit)).unwrap();
                }
                // the reservation is there
                SwarmEvent::NewListenAddr { .. } => return,
                _ => {}
            }
        }
    };
    tokio::time::timeout(PATIENCE, opened)
        .await
        .expect("the fake host never opened its room");
    let (answered, mut answers) = unbounded_channel();
    tokio::spawn(async move {
        // held as long as the host runs; it says nothing on it
        let _line = line;
        loop {
            tokio::select! {
                event = swarm.select_next_some() => {
                    let SwarmEvent::Behaviour(OlderBehaviourEvent::Meet(
                        libp2p::request_response::Event::Message {
                            message: libp2p::request_response::Message::Request {
                                request, channel, ..
                            },
                            ..
                        },
                    )) = event else {
                        continue;
                    };
                    if let Some(offers) = &offers {
                        offers.fetch_add(1, Ordering::Relaxed);
                    }
                    let (control, answered) = (control.clone(), answered.clone());
                    tokio::spawn(async move {
                        let answer = control.answer(&request.msg).await;
                        let answer = answer.map(|a| mislead(&a)).map_err(|e| e.to_string());
                        answered.send((channel, answer)).ok();
                    });
                }
                Some((channel, answer)) = answers.recv() => {
                    let meet = swarm.behaviour_mut().meet.as_mut().unwrap();
                    meet.send_response(channel, answer).ok();
                }
            }
        }
    })
}

impl Drop for OlderHost {
    fn drop(&mut self) {
        self.0.abort();
    }
}
