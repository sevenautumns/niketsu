//! A peer is answered as soon as it asks for a room, whether it identified
//! or not, and the relay carries nothing between two peers: it reserves no
//! circuit.

use std::time::Duration;

use futures::StreamExt;
use libp2p::core::muxing::StreamMuxerBox;
use libp2p::core::transport::Boxed;
use libp2p::core::upgrade::Version;
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{self, ProtocolSupport};
use libp2p::swarm::SwarmEvent;
use libp2p::{Multiaddr, PeerId, StreamProtocol, Transport, noise, relay, tcp, websocket, yamux};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, AuthStatus};
use niketsu_relay::config::Config;
use niketsu_relay::relay::Relay;

/// The code `NetworkBehaviour` derives has calls to the relay client that
/// are never reached, which rustc reports.
#[allow(unreachable_code)]
mod derived {
    use super::*;

    /// A host that does not identify, and asks for a circuit, as niketsu
    /// did before the relay introduced peers over their lines.
    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct Silent {
        pub(super) relay_client: relay::client::Behaviour,
        pub(super) auth: request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
    }
}
use derived::{Silent, SilentEvent};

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
async fn a_peer_is_answered_at_once_and_given_no_circuit() {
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

    let refused = async {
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
                )) => panic!("the relay reserved a circuit"),
                SwarmEvent::ListenerClosed { reason, .. } => return reason,
                _ => {}
            }
        }
    };
    let reason = tokio::time::timeout(PATIENCE, refused)
        .await
        .expect("the host was never answered, or never refused a circuit");
    assert!(reason.is_err(), "{reason:?}");
}
