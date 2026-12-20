//! A hole punch between two peers, in the order whoever introduces them
//! gives it (see [`niketsu_protocol::punch`]): the one asked for opens its
//! NAT for the one that asked and says so, and only then the one that asked
//! dials it, and again after a while, until they are linked. QUIC only.
//!
//! The relay introduces a guest to its host over their lines, the host two
//! members of its room over their streams (see [`super::introduce`]).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;
use futures::{FutureExt, StreamExt};
use libp2p::multiaddr::Protocol;
use libp2p::swarm::dial_opts::{DialOpts, PeerCondition};
use libp2p::{Multiaddr, PeerId};
use niketsu_protocol::punch::{FromRelay, Other, ToRelay, Told, quic_socket};
use tracing::{debug, info, warn};

use super::{Session, platform};
use crate::messages::NiketsuMessage;
use crate::timing::{DIRECT_CONNECT_TIMEOUT, LIBP2P_OPENS, REDIALS};

/// Who introduced this peer to another, and hears back over what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Via {
    /// The relay, over the line.
    Relay,
    /// The host of the room, over the room's stream.
    Host,
}

/// What comes of a punch in time.
#[derive(Debug)]
pub(crate) enum Punched {
    /// This peer's NAT is open for the peer, which is to be said.
    Ready(PeerId, Via),
    /// The peer is to be dialed again, unless it is linked by now.
    Again(PeerId),
    /// A member asked to be met is not linked in time, unless it is by now.
    TooLate(PeerId),
}

/// The punches of this peer that are under way.
#[derive(Default)]
pub(crate) struct Punches {
    /// The peers this one opened its NAT for, until they are linked, with
    /// the packets that open it. None where libp2p opens it.
    opening: HashMap<PeerId, Option<platform::Opening>>,
    /// The peers this one dials, until they are linked, and where.
    dialing: HashMap<PeerId, Multiaddr>,
    waiting: FuturesUnordered<BoxFuture<'static, Punched>>,
}

impl Punches {
    /// What comes next of the punches; never while none waits.
    pub(crate) async fn next(&mut self) -> Punched {
        match self.waiting.next().await {
            Some(punched) => punched,
            None => std::future::pending().await,
        }
    }

    /// Whether this peer opened its NAT for `peer`, which is not linked yet.
    pub(super) fn opens(&self, peer: &PeerId) -> bool {
        self.opening.contains_key(peer)
    }

    /// Whether this peer dials `peer`, which is not linked yet.
    pub(super) fn dials(&self, peer: &PeerId) -> bool {
        self.dialing.contains_key(peer)
    }

    /// `peer` is linked: the punch is over.
    pub(super) fn linked(&mut self, peer: &PeerId) {
        self.opening.remove(peer);
        self.dialing.remove(peer);
    }

    fn after(&mut self, wait: Duration, punched: Punched) {
        let waited = async move {
            n0_future::time::sleep(wait).await;
            punched
        };
        self.waiting.push(waited.boxed());
    }
}

/// The address of QUIC at `socket`.
fn quic(socket: SocketAddr) -> Multiaddr {
    Multiaddr::from(socket.ip())
        .with(Protocol::Udp(socket.port()))
        .with(Protocol::QuicV1)
}

impl Session {
    /// Opens this peer's NAT for `other`, who is about to dial it, and says
    /// so once it is open. Where the socket of this peer's QUIC is not found,
    /// libp2p opens the NAT with a dial in the listener's role from a port of
    /// its own (alone, `override_role` dials as any client does, with
    /// packets that arrive).
    pub(super) fn punch_open(&mut self, other: Other, via: Via) {
        let Other { peer, addr } = other;
        info!(%peer, %addr, "Opening the NAT for a peer");
        let port = self
            .net
            .swarm
            .listeners()
            .filter_map(quic_socket)
            .find(|listener| listener.is_ipv4() == addr.is_ipv4())
            .map(|listener| listener.port());
        let opened = match port.map(|port| platform::open_nat(port, addr)) {
            Some(Ok(opening)) => Some(opening),
            Some(Err(error)) => {
                debug!(%error, "No socket of QUIC's to open the NAT from; libp2p opens it");
                None
            }
            None => {
                warn!(%addr, "No listener of QUIC's of the family of a peer to open the NAT for");
                None
            }
        };
        let wait = match opened {
            Some(_) => Duration::ZERO,
            None => {
                let dial = DialOpts::peer_id(peer)
                    .addresses(vec![quic(addr)])
                    .condition(PeerCondition::Always)
                    .override_role()
                    .allocate_new_port()
                    .build();
                if let Err(error) = self.net.swarm.dial(dial) {
                    warn!(%peer, %error, "Failed to have libp2p open the NAT");
                }
                LIBP2P_OPENS
            }
        };
        self.punches.opening.insert(peer, opened);
        self.punches.after(wait, Punched::Ready(peer, via));
    }

    /// Dials `other`, whose NAT is open for this peer, now and after each
    /// of [`REDIALS`] while they are not linked.
    pub(super) fn punch_dial(&mut self, other: Other) {
        let Other { peer, addr } = other;
        info!(%peer, %addr, "Dialing a peer whose NAT is open");
        let addr = quic(addr).with(Protocol::P2p(peer));
        self.punches.dialing.insert(peer, addr);
        self.dial_punched(peer);
        for wait in REDIALS {
            self.punches.after(wait, Punched::Again(peer));
        }
    }

    pub(super) fn punched(&mut self, punched: Punched) {
        match punched {
            Punched::Ready(peer, via) => self.say(via, ToRelay::Opened(peer)),
            Punched::Again(peer) => self.dial_punched(peer),
            Punched::TooLate(peer) if !self.links.is_linked(&peer) => {
                self.punches.linked(&peer);
                self.fs_unmet(peer);
            }
            Punched::TooLate(_) => {}
        }
    }

    /// Asks the host of the room to introduce this member to `peer`, a
    /// member it is not linked to, and gives up on it after the time a guest
    /// waits for its host.
    pub(super) fn punch_meet(&mut self, peer: PeerId) {
        info!(%peer, "Asking the host to meet a member");
        self.say(Via::Host, ToRelay::Meet(peer));
        self.punches
            .after(DIRECT_CONNECT_TIMEOUT, Punched::TooLate(peer));
    }

    /// What the host of the room says of meeting another member.
    pub(super) fn introduced(&mut self, msg: FromRelay) {
        match msg {
            FromRelay::Open(other) => self.punch_open(other, Via::Host),
            FromRelay::Dial(other) => self.punch_dial(other),
            FromRelay::Offer(peer) => {
                let Some(circuit) = self.net.host_circuit() else {
                    return self.fs_unmet(peer);
                };
                info!(%peer, "Dialing a member over the host's circuit, to meet over WebRTC");
                let dial = DialOpts::peer_id(peer)
                    .addresses(vec![circuit.with(Protocol::P2p(peer))])
                    .build();
                if let Err(error) = self.net.swarm.dial(dial) {
                    warn!(%peer, %error, "Failed to dial a member over the host's circuit");
                    self.fs_unmet(peer);
                }
            }
            FromRelay::NoWay(peer) | FromRelay::Outdated(peer) => {
                info!(%peer, "The host knows no way to a member");
                self.punches.linked(&peer);
                self.fs_unmet(peer);
            }
        }
    }

    /// Tells each member what the host, as who introduces them, tells it.
    pub(super) fn introduce(&mut self, told: Told) {
        for (peer, punched) in told {
            let msg = NiketsuMessage::Punched { punched };
            self.streams.send(msg, |member| *member == peer);
        }
    }

    fn dial_punched(&mut self, peer: PeerId) {
        let Some(addr) = self.punches.dialing.get(&peer) else {
            return;
        };
        if self.links.is_linked(&peer) {
            return;
        }
        debug!(%peer, %addr, "Dialing a peer whose NAT is open");
        let dial = DialOpts::peer_id(peer)
            .addresses(vec![addr.clone()])
            // one dial may be on its way still: this one is the next try
            .condition(PeerCondition::Always)
            .build();
        if let Err(error) = self.net.swarm.dial(dial) {
            warn!(%peer, %error, "Failed to dial a peer whose NAT is open");
        }
    }

    /// Tells whoever introduced this peer `msg`.
    fn say(&mut self, via: Via, msg: ToRelay) {
        match via {
            Via::Relay => self.line.say(msg),
            Via::Host => {
                let host = self.net.host;
                let msg = NiketsuMessage::Punch { punch: msg };
                self.streams.send(msg, |peer| *peer == host);
            }
        }
    }
}
