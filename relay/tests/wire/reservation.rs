//! The first host of a relay that has just started is given a reservation
//! with the relay's address in it, though the relay learns that address
//! only from a peer's identify.

use std::time::Duration;

use futures::StreamExt;
use libp2p::core::muxing::StreamMuxerBox;
use libp2p::core::transport::Boxed;
use libp2p::core::upgrade::Version;
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{self, ProtocolSupport};
use libp2p::swarm::SwarmEvent;
use libp2p::{
    Multiaddr, PeerId, StreamProtocol, Transport, identify, noise, relay, tcp, websocket, yamux,
};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, AuthStatus};
use niketsu_relay::config::Config;
use niketsu_relay::relay::Relay;

/// The code `NetworkBehaviour` derives has calls to the relay client that
/// are never reached, which rustc reports.
#[allow(unreachable_code)]
mod derived {
    use super::*;

    /// A host that does not identify, so that the relay cannot learn its
    /// address from it.
    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct Silent {
        pub(super) relay_client: relay::client::Behaviour,
        pub(super) auth: request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
    }
}
use derived::{Silent, SilentEvent};

/// How long the relay is given to answer when it must not.
const UNANSWERED: Duration = Duration::from_millis(500);
const PATIENCE: Duration = Duration::from_secs(10);

/// A port of TCP that was free a moment ago.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn websocket(key: &libp2p::identity::Keypair) -> Boxed<(PeerId, StreamMuxerBox)> {
    websocket::Config::new(tcp::tokio::Transport::default())
        .upgrade(Version::V1Lazy)
        .authenticate(noise::Config::new(key).unwrap())
        .multiplex(yamux::Config::default())
        .map(|(peer, muxer), _| (peer, StreamMuxerBox::new(muxer)))
        .boxed()
}

#[tokio::test]
async fn the_first_host_is_answered_once_the_relay_has_an_address_to_hand_out() {
    let port = free_port();
    let config = Config {
        port: 0,
        stun_port: 0,
        websocket_port: port,
        ..Config::default()
    };
    let mut relay = Relay::new(libp2p::identity::Keypair::generate_ed25519(), &config).unwrap();
    let id = *relay.peer_id();
    tokio::spawn(async move { relay.run().await });
    let addr = Multiaddr::from(std::net::Ipv4Addr::LOCALHOST)
        .with(Protocol::Tcp(port))
        .with(Protocol::Ws("/".into()))
        .with(Protocol::P2p(id));

    let mut host = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_other_transport(|key| Ok(websocket(key)))
        .unwrap()
        .with_relay_client(noise::Config::new, yamux::Config::default)
        .unwrap()
        .with_behaviour(|_, relay_client| Silent {
            relay_client,
            auth: request_response::cbor::Behaviour::new(
                [(
                    StreamProtocol::new(AUTH_PROTOCOL),
                    ProtocolSupport::Outbound,
                )],
                request_response::Config::default(),
            ),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    host.dial(addr.clone()).unwrap();

    // alone, it asks for the room and is not answered: the relay knows no
    // address of its own yet
    let alone = async {
        loop {
            match host.select_next_some().await {
                SwarmEvent::ConnectionEstablished { peer_id, .. } => {
                    let request = AuthRequest {
                        room: "room".into(),
                        password: "digest".into(),
                    };
                    host.behaviour_mut().auth.send_request(&peer_id, request);
                }
                SwarmEvent::Behaviour(SilentEvent::Auth(request_response::Event::Message {
                    message: request_response::Message::Response { response, .. },
                    ..
                })) => return response,
                SwarmEvent::Behaviour(SilentEvent::Auth(
                    request_response::Event::OutboundFailure { error, .. },
                )) => panic!("{error}"),
                _ => {}
            }
        }
    };
    if let Ok(response) = tokio::time::timeout(UNANSWERED, alone).await {
        panic!("answered before the relay knew its address: {response:?}");
    }

    // a peer that identifies tells the relay where it is
    let mut other = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_other_transport(|key| Ok(websocket(key)))
        .unwrap()
        .with_behaviour(|key| {
            identify::Behaviour::new(identify::Config::new(
                "/niketsu-identify/1".into(),
                key.public(),
            ))
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    other.dial(addr.clone()).unwrap();
    tokio::spawn(async move {
        loop {
            other.select_next_some().await;
        }
    });

    let reserved = async {
        loop {
            match host.select_next_some().await {
                SwarmEvent::Behaviour(SilentEvent::Auth(request_response::Event::Message {
                    message: request_response::Message::Response { response, .. },
                    ..
                })) => {
                    assert_eq!(response.status, AuthStatus::Ok);
                    assert_eq!(response.peer_id, None, "it hosts");
                    host.listen_on(addr.clone().with(Protocol::P2pCircuit))
                        .unwrap();
                }
                SwarmEvent::Behaviour(SilentEvent::Auth(
                    request_response::Event::OutboundFailure { error, .. },
                )) => panic!("{error}"),
                SwarmEvent::Behaviour(SilentEvent::RelayClient(
                    relay::client::Event::ReservationReqAccepted { .. },
                )) => return,
                SwarmEvent::ListenerClosed { reason, .. } => {
                    panic!("the reservation was refused: {reason:?}")
                }
                _ => {}
            }
        }
    };
    tokio::time::timeout(PATIENCE, reserved)
        .await
        .expect("the host never had its reservation");
}
