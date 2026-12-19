use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::Result;
use futures::StreamExt;
use libp2p::core::Multiaddr;
use libp2p::core::multiaddr::Protocol;
use libp2p::core::upgrade::Version;
use libp2p::identity::Keypair;
use libp2p::relay::RateLimiter;
use libp2p::request_response::{self, ProtocolSupport, ResponseChannel};
use libp2p::swarm::{NetworkBehaviour, SwarmEvent};
use libp2p::{
    PeerId, StreamProtocol, Swarm, Transport, identify, noise, ping, relay, tcp, websocket, yamux,
};
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse, AuthStatus};
use subtle::ConstantTimeEq;
use tracing::{debug, warn};

use crate::config::Config;
use crate::stun;
use crate::timing::{
    CIRCUIT_DURATION, IDLE_CONNECTION_TIMEOUT, PING_INTERVAL, PING_TIMEOUT, QUIC_HANDSHAKE_TIMEOUT,
    QUIC_IDLE_TIMEOUT,
};

/// The code `NetworkBehaviour` derives has calls that are never reached, which
/// rustc reports. An `allow` on a struct does not reach derived code, one on
/// a module around it does.
#[allow(unreachable_code)]
mod derived {
    use super::*;

    #[derive(NetworkBehaviour)]
    pub(super) struct Behaviour {
        pub(super) relay: relay::Behaviour,
        pub(super) ping: ping::Behaviour,
        pub(super) identify: identify::Behaviour,
        pub(super) auth: request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
    }
}
use derived::{Behaviour, BehaviourEvent};

/// The digest of a room's password as its host sent it. It is a digest
/// already and never leaves memory, so it is kept as it is.
struct PasswordDigest(String);

impl PasswordDigest {
    /// Compares in constant time, so the time of an answer does not tell
    /// how much of a guess was right.
    fn matches(&self, digest: &str) -> bool {
        self.0.as_bytes().ct_eq(digest.as_bytes()).into()
    }
}

fn denied() -> AuthResponse {
    AuthResponse {
        status: AuthStatus::Err,
        peer_id: None,
        stun_port: None,
    }
}

type RoomName = String;

struct Room {
    host: PeerId,
    password: PasswordDigest,
}

/// The open rooms and who hosts them. A peer hosts at most one room, and
/// `hosts` is the reverse of `rooms`.
#[derive(Default)]
struct Rooms {
    rooms: HashMap<RoomName, Room>,
    hosts: HashMap<PeerId, RoomName>,
    /// Where STUN is answered, which only who is let in is told.
    stun_port: Option<u16>,
}

impl Rooms {
    fn granted(&self, host: Option<PeerId>) -> AuthResponse {
        AuthResponse {
            status: AuthStatus::Ok,
            peer_id: host,
            stun_port: self.stun_port,
        }
    }

    /// Answers `peer` asking for a room: it joins the room with its
    /// password and learns who hosts it, or opens it when nobody does.
    fn answer(&mut self, peer: PeerId, request: AuthRequest) -> AuthResponse {
        let AuthRequest { room, password } = request;

        let Some(open) = self.get(&room) else {
            debug!(%peer, %room, "Opened room");
            self.open(room, peer, PasswordDigest(password));
            return self.granted(None);
        };
        if !open.password.matches(&password) {
            debug!(%peer, %room, "Refused to join room: wrong password");
            return denied();
        }
        debug!(%peer, %room, host = %open.host, "Joined room");
        // A host asking for its own room is told of no other host.
        self.granted(Some(open.host).filter(|host| *host != peer))
    }

    fn get(&self, name: &str) -> Option<&Room> {
        self.rooms.get(name)
    }

    fn open(&mut self, name: RoomName, host: PeerId, password: PasswordDigest) {
        self.close_hosted_by(host);
        self.hosts.insert(host, name.clone());
        self.rooms.insert(name, Room { host, password });
    }

    fn close_hosted_by(&mut self, host: PeerId) {
        if let Some(name) = self.hosts.remove(&host) {
            self.rooms.remove(&name);
        }
    }
}

/// How often a peer may reserve a circuit, or open one, as libp2p has it:
/// after 30 at once, one in 2 minutes; and from one address, after 60 at
/// once, one a minute. Behind the server in front, every browser comes from
/// its address, which would share that among all of them: a browser that
/// comes through it is limited per peer alone here, and by its own address
/// by that server.
fn limits() -> relay::Config {
    let (burst, every) = (NonZeroU32::new(30), Duration::from_secs(2 * 60));
    let (address_burst, address_every) = (NonZeroU32::new(60), Duration::from_secs(60));
    let (Some(burst), Some(address_burst)) = (burst, address_burst) else {
        unreachable!("neither is zero")
    };
    let by_address = relay::Config {
        reservation_rate_limiters: Vec::new(),
        circuit_src_rate_limiters: Vec::new(),
        ..Default::default()
    }
    .reservation_rate_per_ip(address_burst, address_every)
    .circuit_src_per_ip(address_burst, address_every);
    let but_browsers = |limiters: Vec<Box<dyn RateLimiter>>| {
        limiters
            .into_iter()
            .map(|mut limiter| -> Box<dyn RateLimiter> {
                Box::new(move |peer, addr: &Multiaddr, now| {
                    through_server(addr) || limiter.try_next(peer, addr, now)
                })
            })
    };
    let mut config = relay::Config {
        reservation_rate_limiters: Vec::new(),
        circuit_src_rate_limiters: Vec::new(),
        ..Default::default()
    }
    .reservation_rate_per_peer(burst, every)
    .circuit_src_per_peer(burst, every);
    config
        .reservation_rate_limiters
        .extend(but_browsers(by_address.reservation_rate_limiters));
    config
        .circuit_src_rate_limiters
        .extend(but_browsers(by_address.circuit_src_rate_limiters));
    config
}

/// Whether a peer came over a WebSocket from this machine or its network,
/// where the server in front is. One from anywhere else reached the plain
/// port directly, and is limited by its address as any other.
fn through_server(addr: &Multiaddr) -> bool {
    let near = |ip: Ipv4Addr| ip.is_loopback() || ip.is_private();
    let websocket = addr
        .iter()
        .any(|p| matches!(p, Protocol::Ws(_) | Protocol::Wss(_)));
    let from_near = addr.iter().any(|p| match p {
        Protocol::Ip4(ip) => near(ip),
        Protocol::Ip6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => near(ip),
            None => ip.is_loopback() || ip.is_unique_local(),
        },
        _ => false,
    });
    websocket && from_near
}

pub struct Relay {
    swarm: Swarm<Behaviour>,
    rooms: Rooms,
    /// Who asked for a room before the relay knew an address of its own, in
    /// the order they asked.
    waiting: Vec<(PeerId, AuthRequest, ResponseChannel<AuthResponse>)>,
    stun: Option<stun::Server>,
    circuits: Arc<AtomicUsize>,
}

impl Relay {
    /// A relay that listens on the ports of `config` on every interface:
    /// TCP and QUIC on its port, STUN and WebSockets on their own. Without
    /// either, as their port may be taken, it runs on, and tells no peer of
    /// STUN.
    pub fn new(keypair: Keypair, config: &Config) -> Result<Self> {
        let port = config.port;
        let mut quic_config = libp2p::quic::Config::new(&keypair.clone());
        quic_config.handshake_timeout = QUIC_HANDSHAKE_TIMEOUT;
        quic_config.max_idle_timeout = QUIC_IDLE_TIMEOUT.as_millis() as u32;

        let mut swarm = libp2p::SwarmBuilder::with_existing_identity(keypair)
            .with_tokio()
            .with_tcp(
                tcp::Config::default(),
                noise::Config::new,
                yamux::Config::default,
            )?
            .with_quic_config(|_| quic_config)
            .with_other_transport(|key| {
                Ok(websocket::Config::new(tcp::tokio::Transport::default())
                    .upgrade(Version::V1Lazy)
                    .authenticate(noise::Config::new(key)?)
                    .multiplex(yamux::Config::default()))
            })?
            .with_behaviour(|key| {
                let mut relay = relay::Behaviour::new(
                    key.public().to_peer_id(),
                    // Circuits through the public relay are only a hole-punch
                    // rendezvous: the client keeps all niketsu protocols off
                    // relayed connections (see DirectOnly in the communicator), so
                    // nothing but identify/DCUtR/ping ever flows here, for no
                    // longer than a client waits for its punch (see
                    // CIRCUIT_DURATION). The byte cap guards against peers
                    // that don't play by DirectOnly's rules.
                    relay::Config {
                        max_circuits: 128,
                        max_circuits_per_peer: 4,
                        max_circuit_duration: CIRCUIT_DURATION,
                        max_circuit_bytes: 128 * 1024,
                        ..limits()
                    },
                );
                // A relay serves from the start. On its own it would only once
                // it knows an external address, which it first learns from a
                // peer that may already be asking for a reservation.
                relay.set_status(Some(relay::Status::Enable));
                Behaviour {
                    relay,
                    ping: ping::Behaviour::new(
                        ping::Config::new()
                            .with_interval(PING_INTERVAL)
                            .with_timeout(PING_TIMEOUT),
                    ),
                    identify: identify::Behaviour::new(identify::Config::new(
                        "/identify/1".to_string(),
                        key.public(),
                    )),
                    auth: request_response::cbor::Behaviour::new(
                        [(StreamProtocol::new(AUTH_PROTOCOL), ProtocolSupport::Full)],
                        request_response::Config::default(),
                    ),
                }
            })?
            .with_swarm_config(|c| c.with_idle_connection_timeout(IDLE_CONNECTION_TIMEOUT))
            .build();

        for ip in [
            IpAddr::from(Ipv4Addr::UNSPECIFIED),
            IpAddr::from(Ipv6Addr::UNSPECIFIED),
        ] {
            let ip = Multiaddr::from(ip);
            swarm.listen_on(ip.clone().with(Protocol::Tcp(port)))?;
            swarm.listen_on(ip.clone().with(Protocol::Udp(port)).with(Protocol::QuicV1))?;
            let websocket = ip
                .with(Protocol::Tcp(config.websocket_port))
                .with(Protocol::Ws("/".into()));
            if let Err(error) = swarm.listen_on(websocket.clone()) {
                warn!(%websocket, %error, "Not taking WebSockets");
            }
        }

        let stun = stun::Server::bind(config.stun_port);
        let rooms = Rooms {
            stun_port: stun.as_ref().and_then(stun::Server::port),
            ..Rooms::default()
        };
        Ok(Self {
            swarm,
            rooms,
            waiting: Vec::new(),
            stun,
            circuits: Arc::default(),
        })
    }

    pub fn peer_id(&self) -> &PeerId {
        self.swarm.local_peer_id()
    }

    /// How many circuits are open, as long as the relay runs.
    pub fn circuits(&self) -> Arc<AtomicUsize> {
        self.circuits.clone()
    }

    /// Where STUN is answered, if it is.
    pub fn stun_port(&self) -> Option<u16> {
        self.rooms.stun_port
    }

    pub async fn run(&mut self) {
        let stun = self.stun.take();
        let answering = async {
            match &stun {
                Some(stun) => stun.serve().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = answering => {}
            () = self.relay() => {}
        }
    }

    async fn relay(&mut self) {
        loop {
            match self.swarm.next().await.expect("Infinite Stream.") {
                SwarmEvent::Behaviour(BehaviourEvent::Relay(event)) => match event {
                    relay::Event::CircuitReqAccepted {
                        src_peer_id,
                        dst_peer_id,
                    } => {
                        let open = self.circuits.fetch_add(1, Ordering::Relaxed) + 1;
                        debug!(%src_peer_id, %dst_peer_id, open, "Circuit opened");
                    }
                    relay::Event::CircuitClosed {
                        src_peer_id,
                        dst_peer_id,
                        ..
                    } => {
                        let open = self.circuits.fetch_sub(1, Ordering::Relaxed) - 1;
                        debug!(%src_peer_id, %dst_peer_id, open, "Circuit closed");
                    }
                    _ => {}
                },
                SwarmEvent::Behaviour(BehaviourEvent::Identify(identify::Event::Received {
                    info: identify::Info { observed_addr, .. },
                    ..
                })) => {
                    debug!(%observed_addr, "Added external address");
                    // reaches the relay's behaviour at once, so the
                    // reservations of those answered now carry it
                    self.swarm.add_external_address(observed_addr);
                    for (peer, request, channel) in std::mem::take(&mut self.waiting) {
                        self.answer(peer, request, channel);
                    }
                }
                // A host is gone with its last connection; a peer may hold
                // several, e.g. over TCP and QUIC.
                SwarmEvent::ConnectionClosed {
                    peer_id,
                    cause,
                    num_established,
                    ..
                } => {
                    debug!(%peer_id, ?cause, num_established, "Connection closed");
                    if num_established == 0 {
                        self.rooms.close_hosted_by(peer_id);
                    }
                }
                SwarmEvent::OutgoingConnectionError { peer_id, error, .. } => {
                    debug!(?peer_id, ?error, "Outgoing connection failed");
                    if let Some(peer_id) = peer_id
                        && !self.swarm.is_connected(&peer_id)
                    {
                        self.rooms.close_hosted_by(peer_id);
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Auth(request_response::Event::Message {
                    peer,
                    message,
                    ..
                })) => match message {
                    request_response::Message::Request {
                        request, channel, ..
                    } => {
                        // A host asks for its reservation once it is
                        // answered, and refuses one without an address of
                        // the relay's. The relay learns its address from a
                        // peer's identify, which may come after the request:
                        // until then it waits. A peer that never identifies
                        // waits for another's, or until its request times
                        // out; every niketsu identifies.
                        if self.swarm.external_addresses().next().is_none() {
                            debug!(%peer, "Auth request waits for an address of the relay's");
                            self.waiting.retain(|(_, _, channel)| channel.is_open());
                            self.waiting.push((peer, request, channel));
                        } else {
                            self.answer(peer, request, channel);
                        }
                    }
                    request_response::Message::Response { .. } => {
                        debug!(%peer, "Ignored an auth response: the relay asks nothing");
                    }
                },
                _ => {}
            }
        }
    }

    fn answer(
        &mut self,
        peer: PeerId,
        request: AuthRequest,
        channel: ResponseChannel<AuthResponse>,
    ) {
        // one who left, or gave up, opens no room
        if !channel.is_open() {
            debug!(%peer, "Peer left before its auth request was answered");
            return;
        }
        let response = self.rooms.answer(peer, request);
        let auth = &mut self.swarm.behaviour_mut().auth;
        if auth.send_response(channel, response).is_err() {
            debug!(%peer, "Peer left before its auth request was answered");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password() -> PasswordDigest {
        PasswordDigest(String::new())
    }

    fn ask(room: &str, password: &str) -> AuthRequest {
        AuthRequest {
            room: room.into(),
            password: password.into(),
        }
    }

    fn granted(host: Option<PeerId>) -> AuthResponse {
        Rooms::default().granted(host)
    }

    #[test]
    fn a_room_names_its_host_to_those_with_its_password() {
        let (alice, bob) = (PeerId::random(), PeerId::random());
        let mut rooms = Rooms::default();
        assert_eq!(rooms.answer(alice, ask("room", "secret")), granted(None));
        assert_eq!(rooms.answer(bob, ask("room", "guess")), denied());
        assert_eq!(
            rooms.answer(bob, ask("room", "secret")),
            granted(Some(alice))
        );
        assert_eq!(rooms.answer(alice, ask("room", "secret")), granted(None));
    }

    #[test]
    fn browsers_through_the_server_in_front_share_no_limit_of_its_address() {
        let now = std::time::Instant::now();
        // how many of `n` a peer is let through, each a peer of its own, or
        // all the same
        let through = |limiters: &mut Vec<Box<dyn RateLimiter>>, addr: &str, one: bool| {
            let addr: Multiaddr = addr.parse().unwrap();
            let same = PeerId::random();
            (0..100)
                .filter(|_| {
                    let peer = if one { same } else { PeerId::random() };
                    limiters.iter_mut().all(|l| l.try_next(peer, &addr, now))
                })
                .count()
        };
        let desktop = "/ip4/192.0.2.1/udp/4000/quic-v1";
        let through_server = [
            "/ip4/127.0.0.1/tcp/4000/ws",
            "/ip4/10.1.2.3/tcp/4000/ws",
            "/ip4/172.16.0.1/tcp/4000/ws",
            "/ip4/192.168.1.2/tcp/4000/ws",
            "/ip6/::1/tcp/4000/ws",
            "/ip6/fd00::1/tcp/4000/ws",
            "/ip6/::ffff:127.0.0.1/tcp/4000/ws",
        ];
        // the plain port, reached directly
        let directly = [
            "/ip4/192.0.2.2/tcp/4000/ws",
            "/ip4/172.32.0.1/tcp/4000/ws",
            "/ip6/2001:db8::1/tcp/4000/ws",
            "/ip6/::ffff:192.0.2.3/tcp/4000/ws",
        ];
        let config = limits();
        for mut limiters in [
            config.reservation_rate_limiters,
            config.circuit_src_rate_limiters,
        ] {
            assert_eq!(through(&mut limiters, desktop, false), 60);
            for browser in through_server {
                assert_eq!(through(&mut limiters, browser, false), 100, "{browser}");
                assert_eq!(through(&mut limiters, browser, true), 30, "{browser}");
            }
            for browser in directly {
                assert_eq!(through(&mut limiters, browser, false), 60, "{browser}");
            }
        }
    }

    #[test]
    fn who_is_let_in_learns_where_stun_is_answered() {
        let (alice, bob) = (PeerId::random(), PeerId::random());
        let mut rooms = Rooms {
            stun_port: Some(3478),
            ..Rooms::default()
        };
        let told = |response: AuthResponse| response.stun_port;
        assert_eq!(told(rooms.answer(alice, ask("room", "secret"))), Some(3478));
        assert_eq!(told(rooms.answer(bob, ask("room", "secret"))), Some(3478));
        assert_eq!(told(rooms.answer(bob, ask("room", "guess"))), None);
    }

    #[test]
    fn a_host_asking_for_its_room_with_another_password_is_denied() {
        let alice = PeerId::random();
        let mut rooms = Rooms::default();
        assert_eq!(rooms.answer(alice, ask("room", "secret")), granted(None));
        assert_eq!(rooms.answer(alice, ask("room", "guess")), denied());
        assert_eq!(rooms.answer(alice, ask("room", "secret")), granted(None));
    }

    #[test]
    fn a_digest_matches_only_itself() {
        let digest = PasswordDigest("secret".into());
        assert!(digest.matches("secret"));
        assert!(!digest.matches("secreT"));
        assert!(!digest.matches("secre"));
        assert!(!digest.matches("secrets"));
        assert!(!digest.matches(""));
    }

    #[test]
    fn a_host_opening_another_room_leaves_the_first() {
        let alice = PeerId::random();
        let mut rooms = Rooms::default();
        rooms.open("first".into(), alice, password());
        rooms.open("second".into(), alice, password());
        assert!(rooms.get("first").is_none());
        rooms.close_hosted_by(alice);
        assert!(rooms.get("second").is_none());
    }
}
