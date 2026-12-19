//! A browser reaches the relay over a WebSocket, as the server in front
//! passes it on.

use futures::StreamExt;
use libp2p::core::upgrade::Version;
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{self, ProtocolSupport};
use libp2p::swarm::SwarmEvent;
use libp2p::{Multiaddr, StreamProtocol, Transport, identify, noise, tcp, websocket, yamux};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, AuthStatus};
use niketsu_relay::config::Config;
use niketsu_relay::relay::Relay;

type Auth = request_response::cbor::Behaviour<AuthRequest, AuthResponse>;

/// A peer that identifies, as every niketsu does: the relay answers only
/// once a peer told it where it is.
#[derive(libp2p::swarm::NetworkBehaviour)]
struct Peer {
    identify: identify::Behaviour,
    auth: Auth,
}

/// A port of TCP that was free a moment ago.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn relay(websocket_port: u16) -> Relay {
    let config = Config {
        port: 0,
        stun_port: 0,
        websocket_port,
        ..Config::default()
    };
    Relay::new(libp2p::identity::Keypair::generate_ed25519(), &config).unwrap()
}

#[tokio::test]
async fn a_peer_over_a_websocket_is_let_into_a_room() {
    let port = free_port();
    let mut relay = relay(port);
    let (id, stun_port) = (*relay.peer_id(), relay.stun_port());
    tokio::spawn(async move { relay.run().await });

    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_other_transport(|key| {
            Ok(websocket::Config::new(tcp::tokio::Transport::default())
                .upgrade(Version::V1Lazy)
                .authenticate(noise::Config::new(key)?)
                .multiplex(yamux::Config::default()))
        })
        .unwrap()
        .with_behaviour(|key| Peer {
            identify: identify::Behaviour::new(identify::Config::new(
                "/niketsu-identify/1".into(),
                key.public(),
            )),
            auth: Auth::new(
                [(StreamProtocol::new(AUTH_PROTOCOL), ProtocolSupport::Full)],
                request_response::Config::default(),
            ),
        })
        .unwrap()
        .build();
    let addr = Multiaddr::from(std::net::Ipv4Addr::LOCALHOST)
        .with(Protocol::Tcp(port))
        .with(Protocol::Ws("/".into()));
    swarm.add_peer_address(id, addr);
    let request = AuthRequest {
        room: "room".into(),
        password: "digest".into(),
    };
    swarm.behaviour_mut().auth.send_request(&id, request);
    let response = loop {
        match swarm.select_next_some().await {
            SwarmEvent::Behaviour(PeerEvent::Auth(request_response::Event::Message {
                message: request_response::Message::Response { response, .. },
                ..
            })) => break response,
            SwarmEvent::Behaviour(PeerEvent::Auth(request_response::Event::OutboundFailure {
                error,
                ..
            })) => panic!("{error}"),
            _ => {}
        }
    };
    let expected = AuthResponse {
        status: AuthStatus::Ok,
        peer_id: None,
        stun_port,
    };
    assert_eq!(response, expected);
}

#[test]
fn a_taken_port_leaves_the_relay_without_websockets() {
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _guard = runtime.enter();
    relay(taken.local_addr().unwrap().port());
}
