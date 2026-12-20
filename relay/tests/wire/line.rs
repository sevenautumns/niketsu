//! The relay introduces a guest to the host of its room over the lines the
//! two keep to it: the host is asked first to open its NAT for the guest,
//! at the address the relay sees the guest at, and the guest is told to dial
//! only once the host said it did.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::pin::pin;
use std::time::Duration;

use futures::{AsyncWriteExt, StreamExt};
use libp2p::core::upgrade::Version;
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{self, ProtocolSupport};
use libp2p::swarm::SwarmEvent;
use libp2p::{
    Multiaddr, PeerId, Stream, StreamProtocol, Swarm, Transport, identify, noise, tcp, websocket,
    yamux,
};
use niketsu_protocol::punch::{
    FromIntroducer, LINE_PROTOCOL, MESSAGE_MAXIMUM, Other, ToIntroducer,
};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, AuthStatus, frame};
use niketsu_relay::config::Config;
use niketsu_relay::relay::Relay;

const PATIENCE: Duration = Duration::from_secs(10);

/// In a module of its own for the `allow`: the lines have no events, and
/// what the derive makes of that rustc reports as unreachable.
#[allow(unreachable_code)]
mod derived {
    use super::*;

    /// A peer of the relay's as niketsu is one: it identifies, asks for
    /// rooms, and keeps a line.
    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct Peer {
        pub(super) identify: identify::Behaviour,
        pub(super) auth: request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
        pub(super) lines: libp2p_stream::Behaviour,
    }
}
use derived::{Peer, PeerEvent};

/// A relay on a free port of loopback, and where its QUIC is.
fn relay() -> (PeerId, Multiaddr) {
    let (id, addr, _) = relay_with_websocket();
    (id, addr)
}

/// A relay on free ports of loopback, and where its QUIC and its WebSocket
/// are.
fn relay_with_websocket() -> (PeerId, Multiaddr, Multiaddr) {
    let (port, websocket_port, mut relay) = (0..10)
        .find_map(|_| {
            let port = UdpSocket::bind("127.0.0.1:0")
                .ok()?
                .local_addr()
                .ok()?
                .port();
            let free = || UdpSocket::bind("127.0.0.1:0").ok()?.local_addr().ok();
            let websocket_port = free()?.port();
            let config = Config {
                port,
                stun_port: 0,
                websocket_port,
                ..Config::default()
            };
            let keypair = libp2p::identity::Keypair::generate_ed25519();
            Some((port, websocket_port, Relay::new(keypair, &config).ok()?))
        })
        .expect("the relay never started");
    let id = *relay.peer_id();
    tokio::spawn(async move { relay.run().await });
    let addr = Multiaddr::from(Ipv4Addr::LOCALHOST)
        .with(Protocol::Udp(port))
        .with(Protocol::QuicV1)
        .with(Protocol::P2p(id));
    let websocket = Multiaddr::from(Ipv4Addr::LOCALHOST)
        .with(Protocol::Tcp(websocket_port))
        .with(Protocol::Ws("/".into()))
        .with(Protocol::P2p(id));
    (id, addr, websocket)
}

/// Polls `swarm` until `until` is done.
async fn driving<T>(swarm: &mut Swarm<Peer>, until: impl Future<Output = T>) -> T {
    let mut until = pin!(until);
    loop {
        tokio::select! {
            done = &mut until => return done,
            _ = swarm.select_next_some() => {}
        }
    }
}

/// A peer in `room` at the relay, with its line, where the relay sees it,
/// and the host it was named if it joined.
struct Member {
    id: PeerId,
    at: SocketAddr,
    /// None for a peer as niketsu was before the line.
    line: Option<Stream>,
    host: Option<PeerId>,
}

/// A peer that listens on QUIC, reaches the relay at `relay_addr`, opens its
/// line, and then asks for `room`.
async fn member(relay: PeerId, relay_addr: &Multiaddr, room: &str) -> Member {
    joined(relay, relay_addr, room, true).await
}

/// Like [`member`], without a line if not `keeps_line`.
async fn joined(relay: PeerId, relay_addr: &Multiaddr, room: &str, keeps_line: bool) -> Member {
    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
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
            auth: request_response::cbor::Behaviour::new(
                [(
                    StreamProtocol::new(AUTH_PROTOCOL),
                    ProtocolSupport::Outbound,
                )],
                request_response::Config::default(),
            ),
            lines: libp2p_stream::Behaviour::new(),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    let id = *swarm.local_peer_id();
    swarm
        .listen_on("/ip4/127.0.0.1/udp/0/quic-v1".parse().unwrap())
        .unwrap();
    let at = loop {
        if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await {
            break niketsu_protocol::punch::quic_socket(&address).unwrap();
        }
    };
    swarm.dial(relay_addr.clone()).unwrap();
    loop {
        if let SwarmEvent::Behaviour(PeerEvent::Identify(identify::Event::Received { .. })) =
            swarm.select_next_some().await
        {
            break;
        }
    }
    let mut control = swarm.behaviour().lines.new_control();
    let opening = control.open_stream(relay, StreamProtocol::new(LINE_PROTOCOL));
    let line = match keeps_line {
        true => Some(
            driving(&mut swarm, opening)
                .await
                .expect("the relay took no line"),
        ),
        false => None,
    };
    let request = AuthRequest {
        room: room.into(),
        password: "digest".into(),
    };
    swarm.behaviour_mut().auth.send_request(&relay, request);
    let host = loop {
        if let SwarmEvent::Behaviour(PeerEvent::Auth(request_response::Event::Message {
            message: request_response::Message::Response { response, .. },
            ..
        })) = swarm.select_next_some().await
        {
            assert_eq!(response.status, AuthStatus::Ok);
            break response.peer_id;
        }
    };
    tokio::spawn(async move {
        loop {
            swarm.select_next_some().await;
        }
    });
    Member { id, at, line, host }
}

async fn say(member: &mut Member, msg: ToIntroducer) {
    let line = member.line.as_mut().unwrap();
    frame::write(line, &msg, MESSAGE_MAXIMUM).await.unwrap();
}

async fn hear(member: &mut Member) -> FromIntroducer {
    let heard = frame::read(member.line.as_mut().unwrap(), MESSAGE_MAXIMUM);
    tokio::time::timeout(PATIENCE, heard)
        .await
        .expect("the relay said nothing")
        .unwrap()
}

#[tokio::test]
async fn the_host_opens_its_nat_for_the_guest_before_the_guest_dials() {
    let (relay, addr) = relay();
    let mut alice = member(relay, &addr, "room").await;
    let mut bob = member(relay, &addr, "room").await;
    assert_eq!((alice.host, bob.host), (None, Some(alice.id)));

    say(&mut bob, ToIntroducer::Meet(alice.id)).await;
    let open = Other {
        peer: bob.id,
        addr: bob.at,
    };
    assert_eq!(hear(&mut alice).await, FromIntroducer::Open(open));
    let early = tokio::time::timeout(Duration::from_millis(300), hear(&mut bob)).await;
    assert!(early.is_err(), "bob heard before alice opened: {early:?}");

    // both are seen at 127.0.0.1, as behind one router
    let local = vec!["192.168.1.2:5000".parse().unwrap()];
    let opened = ToIntroducer::Opened {
        peer: bob.id,
        local: local.clone(),
    };
    say(&mut alice, opened).await;
    let other = Other {
        peer: alice.id,
        addr: alice.at,
    };
    assert_eq!(hear(&mut bob).await, FromIntroducer::Dial { other, local });
}

/// A guest is introduced to the host of its own room alone.
#[tokio::test]
async fn a_guest_meets_the_host_of_its_room_and_nobody_else() {
    let (relay, addr) = relay();
    let alice = member(relay, &addr, "room").await;
    let carol = member(relay, &addr, "another room").await;
    let mut bob = member(relay, &addr, "room").await;
    for other in [carol.id, bob.id] {
        say(&mut bob, ToIntroducer::Meet(other)).await;
        assert_eq!(hear(&mut bob).await, FromIntroducer::NoWay(other));
    }
    drop(alice);
}

/// A host that keeps no line is a niketsu older than the line, which its
/// guest is told.
#[tokio::test]
async fn a_guest_is_told_that_a_host_without_a_line_is_older() {
    let (relay, addr) = relay();
    let alice = joined(relay, &addr, "room", false).await;
    let mut bob = member(relay, &addr, "room").await;
    say(&mut bob, ToIntroducer::Meet(alice.id)).await;
    assert_eq!(hear(&mut bob).await, FromIntroducer::Outdated(alice.id));
}

/// A guest that comes over a WebSocket is a browser, also while it has not
/// said so in identify (this one never does): it is told to offer to meet
/// its host over WebRTC, and no NAT is opened for it.
#[tokio::test]
async fn a_guest_over_a_websocket_is_told_to_offer_before_it_says_what_it_is() {
    let (relay, addr, websocket) = relay_with_websocket();
    let alice = member(relay, &addr, "room").await;
    let mut bob = member(relay, &websocket, "room").await;
    say(&mut bob, ToIntroducer::Meet(alice.id)).await;
    assert_eq!(hear(&mut bob).await, FromIntroducer::Offer(alice.id));
}

/// A frame larger than a message of the line ends the line.
#[tokio::test]
async fn a_frame_larger_than_a_message_ends_the_line() {
    let (relay, addr) = relay();
    let alice = member(relay, &addr, "room").await;
    let mut line = alice.line.unwrap();
    let len = u32::try_from(MESSAGE_MAXIMUM + 1).unwrap();
    line.write_all(&len.to_be_bytes()).await.unwrap();
    line.flush().await.unwrap();
    let heard = frame::read::<FromIntroducer>(&mut line, MESSAGE_MAXIMUM);
    let heard = tokio::time::timeout(PATIENCE, heard)
        .await
        .expect("the line stayed open");
    assert!(heard.is_err(), "{heard:?}");
}
