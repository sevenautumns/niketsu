//! Peers with a real swarm each, noise and yamux on top of the transport,
//! and a link between two of them that can be slowed.

// each test uses a part of it
#![allow(dead_code, unused_imports)]

mod bytes;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use libp2p::core::Transport;
use libp2p::core::upgrade::Version;
use libp2p::identity::Keypair;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::{ConnectionId, SwarmEvent};
use libp2p::{Multiaddr, PeerId, StreamProtocol, SwarmBuilder, noise, yamux};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

/// Long enough for anything on loopback.
pub const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug)]
pub enum Seen {
    Connected(PeerId, ConnectionId),
    Closed(PeerId, ConnectionId),
    DialFailed(String),
    IncomingFailed(String),
}

pub struct Peer {
    pub id: PeerId,
    pub control: niketsu_webrtc::Control,
    pub streams: libp2p_stream::Control,
    dials: mpsc::UnboundedSender<Multiaddr>,
    events: mpsc::UnboundedReceiver<Seen>,
    swarm: JoinHandle<()>,
}

impl Drop for Peer {
    /// The swarm goes, and with it its connections.
    fn drop(&mut self) {
        self.swarm.abort();
    }
}

impl Peer {
    pub fn new() -> Self {
        Self::with(niketsu_webrtc::Config::default())
    }

    pub fn with(config: niketsu_webrtc::Config) -> Self {
        let key = Keypair::generate_ed25519();
        let id = key.public().to_peer_id();
        let (transport, control) = niketsu_webrtc::new(config);
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_other_transport(|key| {
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(
                    transport
                        .upgrade(Version::V1Lazy)
                        .authenticate(noise::Config::new(key)?)
                        .multiplex(yamux::Config::default()),
                )
            })
            .unwrap()
            .with_behaviour(|_| libp2p_stream::Behaviour::new())
            .unwrap()
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(120)))
            // the transport's own time to open is what is tested
            .with_connection_timeout(Duration::from_secs(60))
            .build();
        let streams = swarm.behaviour().new_control();
        let (dials, mut to_dial) = mpsc::unbounded_channel::<Multiaddr>();
        let (seen, events) = mpsc::unbounded_channel();
        let swarm = tokio::spawn(async move {
            loop {
                let event = tokio::select! {
                    Some(addr) = to_dial.recv() => {
                        if let Err(e) = swarm.dial(addr) {
                            _ = seen.send(Seen::DialFailed(e.to_string()));
                        }
                        continue;
                    }
                    event = swarm.select_next_some() => event,
                };
                let event = match event {
                    SwarmEvent::ConnectionEstablished {
                        peer_id,
                        connection_id,
                        ..
                    } => Seen::Connected(peer_id, connection_id),
                    SwarmEvent::ConnectionClosed {
                        peer_id,
                        connection_id,
                        ..
                    } => Seen::Closed(peer_id, connection_id),
                    SwarmEvent::OutgoingConnectionError { error, .. } => {
                        Seen::DialFailed(error.to_string())
                    }
                    SwarmEvent::IncomingConnectionError { error, .. } => {
                        Seen::IncomingFailed(format!("{error:?}"))
                    }
                    _ => continue,
                };
                _ = seen.send(event);
            }
        });
        Self {
            id,
            control,
            streams,
            dials,
            events,
            swarm,
        }
    }

    pub fn dial(&self, addr: Multiaddr) {
        self.dials.send(addr).unwrap();
    }

    pub async fn next(&mut self) -> Seen {
        timeout(PATIENCE, self.events.recv())
            .await
            .expect("an event in time")
            .expect("the swarm runs")
    }

    pub async fn connected(&mut self) -> ConnectionId {
        match self.next().await {
            Seen::Connected(_, id) => id,
            other => panic!("not connected: {other:?}"),
        }
    }
}

/// `a` offers and dials, `b` answers. Each description passes through
/// `rewrite` on its way.
pub async fn connect_with(
    a: &mut Peer,
    b: &mut Peer,
    rewrite_offer: impl FnOnce(String) -> String,
    rewrite_answer: impl FnOnce(String) -> String,
) {
    let (offer, pending) = a.control.offer().await.unwrap();
    let answer = b.control.answer(&rewrite_offer(offer)).await.unwrap();
    let addr = pending.accept(&rewrite_answer(answer)).await.unwrap();
    assert!(!addr.iter().any(|p| p == Protocol::P2pCircuit));
    a.dial(addr.with(Protocol::P2p(b.id)));
    a.connected().await;
    b.connected().await;
}

pub async fn connect(a: &mut Peer, b: &mut Peer) {
    connect_with(a, b, |o| o, |a| a).await
}

pub use bytes::bytes;

pub fn protocol(name: &'static str) -> StreamProtocol {
    StreamProtocol::new(name)
}

/// Answers every stream of `name` with what `serve` makes of it.
pub fn serve<F, Fut>(peer: &Peer, name: &'static str, serve: F)
where
    F: Fn(libp2p::Stream) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut incoming = peer.streams.clone().accept(protocol(name)).unwrap();
    tokio::spawn(async move {
        while let Some((_, stream)) = incoming.next().await {
            tokio::spawn(serve(stream));
        }
    });
}

pub async fn open(peer: &Peer, to: PeerId, name: &'static str) -> libp2p::Stream {
    let mut streams = peer.streams.clone();
    streams.open_stream(to, protocol(name)).await.unwrap()
}

/// The addresses a description names, IPv4 on loopback.
pub fn loopback_candidate(sdp: &str) -> SocketAddr {
    sdp.lines()
        .filter_map(|l| l.strip_prefix("a=candidate:"))
        .find_map(|c| {
            let fields: Vec<&str> = c.split_whitespace().collect();
            (fields[4] == "127.0.0.1").then(|| format!("127.0.0.1:{}", fields[5]).parse().unwrap())
        })
        .expect("an address on loopback")
}

/// The description with `addr` as its one address.
pub fn only_candidate(sdp: &str, addr: SocketAddr) -> String {
    let line = format!(
        "a=candidate:1 1 udp 2130706431 {} {} typ host",
        addr.ip(),
        addr.port()
    );
    let mut out = String::new();
    let mut put = false;
    for l in sdp.lines() {
        if l.starts_with("a=candidate:") {
            if !put {
                out += &line;
                out += "\r\n";
                put = true;
            }
        } else {
            out += l;
            out += "\r\n";
        }
    }
    out
}

/// A home's link: so many bits a second each way, a delay, and a router
/// that drops what would wait longer than `queue`.
#[derive(Clone, Copy)]
pub struct Shape {
    pub bits_per_s: f64,
    pub delay: Duration,
    pub queue: Duration,
}

/// Stands between `a` and `b`: `for_a` is where `b` reaches `a`, `for_b`
/// where `a` reaches `b`.
pub struct Link {
    pub for_a: SocketAddr,
    pub for_b: SocketAddr,
    sockets: Option<(Arc<UdpSocket>, Arc<UdpSocket>)>,
    tasks: Vec<JoinHandle<()>>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.tasks.iter().for_each(JoinHandle::abort);
    }
}

impl Link {
    pub async fn bind() -> Self {
        let socket = || async {
            let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            // as the crate's own: the system's usual one loses a burst before
            // the router would, and SCTP waits a second for each datagram
            _ = socket2::SockRef::from(&socket).set_recv_buffer_size(4 << 20);
            Arc::new(socket)
        };
        let (for_a, for_b) = (socket().await, socket().await);
        Self {
            for_a: for_a.local_addr().unwrap(),
            for_b: for_b.local_addr().unwrap(),
            sockets: Some((for_a, for_b)),
            tasks: Vec::new(),
        }
    }

    /// Carries between `a` and `b`. What came before waits in the sockets.
    pub fn start(&mut self, a: SocketAddr, b: SocketAddr, shape: Shape) {
        let (for_a, for_b) = self.sockets.take().expect("started once");
        self.tasks
            .extend(direction(for_a.clone(), for_b.clone(), a, shape));
        self.tasks.extend(direction(for_b, for_a, b, shape));
    }
}

/// What arrives on `from` leaves `out` for `to`, shaped.
fn direction(
    from: Arc<UdpSocket>,
    out: Arc<UdpSocket>,
    to: SocketAddr,
    shape: Shape,
) -> [JoinHandle<()>; 2] {
    let (queued, mut wire) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let receive = tokio::spawn(async move {
        let mut buf = vec![0; 2048];
        let mut free = Instant::now();
        loop {
            let Ok((n, _)) = from.recv_from(&mut buf).await else {
                continue;
            };
            let now = Instant::now();
            free = free.max(now);
            if free - now > shape.queue {
                continue;
            }
            free += Duration::from_secs_f64(n as f64 * 8.0 / shape.bits_per_s);
            _ = queued.send((free + shape.delay, buf[..n].to_vec()));
        }
    });
    let send = tokio::spawn(async move {
        while let Some((at, datagram)) = wire.recv().await {
            sleep_until(at).await;
            _ = out.send_to(&datagram, to).await;
        }
    });
    [receive, send]
}
