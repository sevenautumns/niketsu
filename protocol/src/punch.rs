//! How two peers are introduced so that they connect directly, without a
//! connection through anybody else: the relay introduces a guest to the host
//! of its room, over a stream that each peer keeps to the relay, its line;
//! and the host introduces two of its members to each other the same way,
//! over the room's stream.
//!
//! The one who introduces sends nothing of what the peers share, and names a
//! peer only at the address it sees that peer at, never at one the peer
//! names, but for where a peer listens in its own network, which goes only
//! to a peer seen at the same address from outside. The order is what counts:
//! the other opens its NAT first, and only then the asker hears of it and
//! dials. Some routers remember a packet that comes before their own peer
//! sent anything there, and then give that peer another port.
//!
//! A browser opens no NAT. Where one of the two is a browser, the asker
//! offers to meet over WebRTC and the other answers, each a [`Description`]
//! that whoever introduces them passes on, and the asker dials what the
//! answer leads to.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use libp2p::multiaddr::Protocol;
use libp2p::{Multiaddr, PeerId};
use serde::{Deserialize, Serialize};

/// The protocol of the line, a stream of `libp2p-stream` to the relay.
pub const LINE_PROTOCOL: &str = "/niketsu-punch/1";

/// What a browser calls itself in identify. A peer that does cannot open a
/// NAT; it meets others over WebRTC.
pub const BROWSER_AGENT: &str = "niketsu-browser";

/// The most a message of the line takes on the wire. Every field of a
/// message has a maximum, and they add up to less.
pub const MESSAGE_MAXIMUM: u64 = 4 * 1024;

/// What a peer tells whoever introduces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToIntroducer {
    /// Introduce me to this peer: the host of the room the relay let me
    /// into, or, over the room's stream, another member.
    Meet(PeerId),
    /// My NAT is open for this peer, which may dial me now; and where I
    /// listen in my own network, in case the two of us share it.
    Opened {
        peer: PeerId,
        #[serde(with = "texts")]
        local: Vec<SocketAddr>,
    },
    /// My offer to meet this peer over WebRTC, as I was told to make.
    Offer { peer: PeerId, offer: Description },
    /// My answer to this peer's offer.
    Answer { peer: PeerId, answer: Description },
}

/// What whoever introduces tells a peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromIntroducer {
    /// To the one that was asked for: open your NAT for this peer, and say
    /// so.
    Open(Other),
    /// To the one that asked: the other's NAT is open, dial it; and, if
    /// the two are seen at one address, where it listens in its own
    /// network, private addresses alone.
    Dial {
        other: Other,
        #[serde(with = "texts")]
        local: Vec<SocketAddr>,
    },
    /// To the one that asked: one of the two is a browser, so they meet
    /// over WebRTC, and the asker offers.
    Offer(PeerId),
    /// To the one that was asked for: this peer's offer, to be answered.
    Offered { peer: PeerId, offer: Description },
    /// To the one that asked: this peer's answer to its offer.
    Answered { peer: PeerId, answer: Description },
    /// The peer cannot be met this way: it is gone, it is no host or member
    /// to be met, or the two have no family of addresses in common.
    NoWay(PeerId),
    /// The peer keeps no line: it is a niketsu older than the line, which
    /// cannot be met without a relay in between.
    Outdated(PeerId),
}

/// Another peer, where it speaks QUIC as whoever introduces it sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    pub peer: PeerId,
    #[serde(with = "text")]
    pub addr: SocketAddr,
}

/// Addresses as their text, see [`text`].
mod texts {
    use std::net::SocketAddr;

    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(addrs: &[SocketAddr], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(addrs.iter().map(ToString::to_string))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<SocketAddr>, D::Error> {
        let texts = Vec::<String>::deserialize(d)?;
        let parsed = texts.iter().map(|text| text.parse());
        parsed
            .collect::<Result<_, _>>()
            .map_err(serde::de::Error::custom)
    }
}

/// An address as its text, the same in every format: serde's buffering of
/// an internally tagged enum, which the room's messages are, takes the
/// binary form of `SocketAddr` for a map and then expects text.
mod text {
    use std::net::SocketAddr;

    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(addr: &SocketAddr, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(addr)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<SocketAddr, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What a peer says of itself to meet another over WebRTC, an offer or an
/// answer: what the other needs to know of it, with every address it may
/// be reached at, so that nothing trickles. A peer makes the rest of a
/// session description from it, the same each time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    /// SHA-256 of its certificate, which noise later proves it has.
    pub fingerprint: [u8; 32],
    pub ufrag: String,
    pub pwd: String,
    /// Which end of DTLS it is.
    pub setup: Setup,
    pub candidates: Vec<Candidate>,
}

/// Which end of DTLS a peer is: the offerer either, the answerer the one it
/// chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setup {
    ActPass,
    Active,
    Passive,
}

/// Where a peer may be reached over UDP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// An IP address, or the name a browser hides its own behind.
    pub host: String,
    pub port: u16,
    pub priority: u32,
    pub kind: CandidateKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CandidateKind {
    /// An address of its own.
    Host,
    /// Where a STUN server saw it.
    ServerReflexive,
    /// Where the other saw it.
    PeerReflexive,
    /// A TURN server's.
    Relayed,
}

impl Description {
    /// The longest `ufrag` and `pwd` taken; a browser's are a few dozen
    /// characters.
    pub const CREDENTIAL_MAXIMUM: usize = 128;
    /// The most candidates taken; more than a peer with many interfaces
    /// has. A peer that has more names the first.
    pub const CANDIDATES_MAXIMUM: usize = 16;
    /// The longest host of a candidate: an IPv6 address, or a browser's
    /// name for one of its own (a UUID and `.local`).
    pub const HOST_MAXIMUM: usize = 64;

    /// Whether every field is within its maximum, and could be one of a
    /// description: what a peer and whoever passes it on check first.
    pub fn fits(&self) -> bool {
        let credential = |c: &str| {
            (1..=Self::CREDENTIAL_MAXIMUM).contains(&c.len())
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        };
        let host = |h: &str| {
            (1..=Self::HOST_MAXIMUM).contains(&h.len())
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".:-".contains(&b))
        };
        credential(&self.ufrag)
            && credential(&self.pwd)
            && self.candidates.len() <= Self::CANDIDATES_MAXIMUM
            && self.candidates.iter().all(|c| host(&c.host))
    }
}

/// Where `addr` speaks QUIC, if it is an address of QUIC on an IP.
pub fn quic_socket(addr: &Multiaddr) -> Option<SocketAddr> {
    let mut parts = addr.iter();
    let ip = match parts.next()? {
        Protocol::Ip4(ip) => IpAddr::from(ip),
        Protocol::Ip6(ip) => IpAddr::from(ip),
        _ => return None,
    };
    let Protocol::Udp(port) = parts.next()? else {
        return None;
    };
    matches!(parts.next()?, Protocol::QuicV1).then_some(SocketAddr::new(ip, port))
}

/// How whoever introduces two peers sees one of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// A browser, which opens no NAT and meets others over WebRTC.
    Browser,
    /// Where it speaks QUIC; nowhere for a peer that reached whoever
    /// introduces it over TCP alone, which no punch here reaches.
    Quic(Vec<SocketAddr>),
}

/// The most addresses in its own network a peer is told of another.
pub const LOCAL_MAXIMUM: usize = 4;

/// Whether `ip` is of a private network, which leads nowhere but inside it.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private(),
        IpAddr::V6(ip) => ip.is_unique_local(),
    }
}

/// What is told to whom.
pub type Told = Vec<(PeerId, FromIntroducer)>;

/// How long an introduction may take before it is forgotten. The asker
/// gives up well before.
pub const MEETING_LIFETIME: Duration = Duration::from_secs(60);

/// The introductions under way, as whoever makes them keeps them. Time is
/// handed in as the time since some start of the caller's.
#[derive(Debug, Default)]
pub struct Introductions {
    /// By who asked and whom it asked for.
    under_way: HashMap<(PeerId, PeerId), Meeting>,
}

#[derive(Debug)]
struct Meeting {
    since: Duration,
    way: Way,
}

#[derive(Debug, Clone, Copy)]
enum Way {
    /// A punch: where each is seen, in a family both have.
    Punch {
        asker_at: SocketAddr,
        other_at: SocketAddr,
    },
    /// Over WebRTC, until the other answered; whether the asker offered.
    WebRtc { offered: bool },
}

/// Where two peers seen at `asker` and `other` reach each other: an
/// address of each in one family, IPv4 before IPv6.
fn pair(asker: &[SocketAddr], other: &[SocketAddr]) -> Option<(SocketAddr, SocketAddr)> {
    [true, false].into_iter().find_map(|ipv4| {
        let of = |seen: &[SocketAddr]| seen.iter().copied().find(|a| a.is_ipv4() == ipv4);
        Some((of(asker)?, of(other)?))
    })
}

impl Introductions {
    /// `asker` asks to meet `other`, each as seen. Whether the two may meet
    /// at all is the caller's to know. Where one is a browser, the asker
    /// offers to meet over WebRTC.
    pub fn meet(
        &mut self,
        asker: PeerId,
        asker_seen: &Seen,
        other: PeerId,
        other_seen: &Seen,
        now: Duration,
    ) -> Told {
        self.under_way
            .retain(|_, meeting| now.saturating_sub(meeting.since) < MEETING_LIFETIME);
        self.under_way.remove(&(asker, other));
        let (Seen::Quic(asker_seen), Seen::Quic(other_seen)) = (asker_seen, other_seen) else {
            let way = Way::WebRtc { offered: false };
            self.under_way
                .insert((asker, other), Meeting { since: now, way });
            return vec![(asker, FromIntroducer::Offer(other))];
        };
        let Some((asker_at, other_at)) = pair(asker_seen, other_seen) else {
            return vec![(asker, FromIntroducer::NoWay(other))];
        };
        let way = Way::Punch { asker_at, other_at };
        self.under_way
            .insert((asker, other), Meeting { since: now, way });
        let open = Other {
            peer: asker,
            addr: asker_at,
        };
        vec![(other, FromIntroducer::Open(open))]
    }

    /// `other` opened its NAT for `asker`, which it was asked to, and
    /// listens at `local` in its own network. Those go to an asker seen at
    /// the other's address, which is behind the same router: a few, and
    /// private ones alone, so that nobody is sent where somebody else
    /// listens.
    pub fn opened(&mut self, other: PeerId, asker: PeerId, local: &[SocketAddr]) -> Told {
        let key = (asker, other);
        let Some(Way::Punch { asker_at, other_at }) = self.under_way.get(&key).map(|m| m.way)
        else {
            return Vec::new();
        };
        self.under_way.remove(&key);
        let local = match asker_at.ip() == other_at.ip() {
            true => local
                .iter()
                .copied()
                .filter(|addr| is_private(addr.ip()))
                .take(LOCAL_MAXIMUM)
                .collect(),
            false => Vec::new(),
        };
        let other = Other {
            peer: other,
            addr: other_at,
        };
        vec![(asker, FromIntroducer::Dial { other, local })]
    }

    /// `asker` offers to meet `other` over WebRTC, which it was told to,
    /// once. A description that does not fit is passed on to nobody.
    pub fn offered(&mut self, asker: PeerId, other: PeerId, offer: Description) -> Told {
        let meeting = self.under_way.get_mut(&(asker, other));
        let Some(Meeting {
            way: Way::WebRtc { offered },
            ..
        }) = meeting
        else {
            return Vec::new();
        };
        if *offered || !offer.fits() {
            return Vec::new();
        }
        *offered = true;
        vec![(other, FromIntroducer::Offered { peer: asker, offer })]
    }

    /// `other` answers the offer of `asker`, once.
    pub fn answered(&mut self, other: PeerId, asker: PeerId, answer: Description) -> Told {
        let key = (asker, other);
        let offered = matches!(
            self.under_way.get(&key),
            Some(Meeting {
                way: Way::WebRtc { offered: true },
                ..
            })
        );
        if !offered || !answer.fits() {
            return Vec::new();
        }
        self.under_way.remove(&key);
        vec![(
            asker,
            FromIntroducer::Answered {
                peer: other,
                answer,
            },
        )]
    }

    /// `peer` is gone: who waits to meet it is told so.
    pub fn gone(&mut self, peer: PeerId) -> Told {
        let mut told = Vec::new();
        self.under_way.retain(|(asker, other), _| {
            if *other == peer {
                told.push((*asker, FromIntroducer::NoWay(peer)));
            }
            *asker != peer && *other != peer
        });
        told
    }
}

/// How often a peer may send whoever introduces it a message: `BURST` at
/// once, and then one every `EVERY`. What comes beyond that is dropped.
#[derive(Debug, Default)]
pub struct Limiter {
    peers: HashMap<PeerId, Allowance>,
}

#[derive(Debug, Clone, Copy)]
struct Allowance {
    left: u32,
    /// Since when `left` was counted.
    counted: Duration,
}

impl Limiter {
    pub const BURST: u32 = 30;
    pub const EVERY: Duration = Duration::from_millis(500);

    /// Whether `peer` may send a message now, which then counts.
    pub fn allows(&mut self, peer: PeerId, now: Duration) -> bool {
        let allowance = self.peers.entry(peer).or_insert(Allowance {
            left: Self::BURST,
            counted: now,
        });
        let earned = now.saturating_sub(allowance.counted).as_millis() / Self::EVERY.as_millis();
        let earned = u32::try_from(earned).unwrap_or(u32::MAX);
        if earned > 0 {
            allowance.left = allowance.left.saturating_add(earned).min(Self::BURST);
            allowance.counted = match allowance.left {
                Self::BURST => now,
                _ => allowance.counted + Self::EVERY * earned,
            };
        }
        if allowance.left == 0 {
            return false;
        }
        allowance.left -= 1;
        true
    }

    pub fn forget(&mut self, peer: &PeerId) {
        self.peers.remove(peer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(addr: &str) -> SocketAddr {
        addr.parse().unwrap()
    }

    fn quic(seen: &[SocketAddr]) -> Seen {
        Seen::Quic(seen.to_vec())
    }

    const SECOND: Duration = Duration::from_secs(1);

    /// The other is asked to open its NAT first, for the asker at the
    /// address seen, and the asker is told to dial only once it did.
    #[test]
    fn the_other_opens_its_nat_before_the_asker_hears_of_it() {
        let (guest, host) = (PeerId::random(), PeerId::random());
        let (guest_at, host_at) = (at("198.51.100.1:4000"), at("203.0.113.1:5000"));
        let mut introductions = Introductions::default();
        let told = introductions.meet(guest, &quic(&[guest_at]), host, &quic(&[host_at]), SECOND);
        let open = Other {
            peer: guest,
            addr: guest_at,
        };
        assert_eq!(told, [(host, FromIntroducer::Open(open))]);
        let local = [at("192.168.1.2:5000")];
        let dial = FromIntroducer::Dial {
            other: Other {
                peer: host,
                addr: host_at,
            },
            local: Vec::new(),
        };
        assert_eq!(introductions.opened(host, guest, &local), [(guest, dial)]);
        assert_eq!(introductions.opened(host, guest, &local), [], "told once");
    }

    /// A peer that opens its NAT for one it was not asked to tells nobody
    /// anything.
    #[test]
    fn an_opening_nobody_asked_for_is_passed_on_to_nobody() {
        let (guest, host, other) = (PeerId::random(), PeerId::random(), PeerId::random());
        let mut introductions = Introductions::default();
        introductions.meet(
            guest,
            &quic(&[at("198.51.100.1:4000")]),
            host,
            &quic(&[at("203.0.113.1:5000")]),
            SECOND,
        );
        assert_eq!(introductions.opened(other, guest, &[]), []);
        assert_eq!(introductions.opened(guest, host, &[]), []);
    }

    /// Where the host listens in its own network goes to a guest seen at the
    /// host's address alone: a few addresses, private ones alone.
    #[test]
    fn a_guest_behind_the_hosts_router_hears_where_it_listens_at_home() {
        let (guest, host) = (PeerId::random(), PeerId::random());
        let home = at("203.0.113.1:5000");
        let local = [
            at("192.168.1.2:5000"),
            at("198.51.100.7:5000"),
            at("[fd00::2]:5000"),
            at("10.0.0.2:5000"),
            at("172.16.0.2:5000"),
            at("10.0.0.3:5000"),
        ];
        let mut introductions = Introductions::default();
        let dialed = |told: Told| match told.as_slice() {
            [(_, FromIntroducer::Dial { local, .. })] => local.clone(),
            _ => panic!("{told:?}"),
        };
        introductions.meet(
            guest,
            &quic(&[at("203.0.113.1:4000")]),
            host,
            &quic(&[home]),
            SECOND,
        );
        let told = dialed(introductions.opened(host, guest, &local));
        let private = [local[0], local[2], local[3], local[4]];
        assert_eq!(told, private, "four, and private ones alone");

        introductions.meet(
            guest,
            &quic(&[at("198.51.100.1:4000")]),
            host,
            &quic(&[home]),
            SECOND,
        );
        let told = dialed(introductions.opened(host, guest, &local));
        assert_eq!(told, [], "seen elsewhere");
    }

    /// Two peers meet in a family of addresses they both have, IPv4 first;
    /// with none in common the asker is told at once that there is no way.
    #[test]
    fn two_peers_meet_in_a_family_they_have_in_common() {
        let (guest, host) = (PeerId::random(), PeerId::random());
        let mut introductions = Introductions::default();
        let (v4, v6) = (at("198.51.100.1:4000"), at("[2001:db8::1]:4000"));
        let (host_v4, host_v6) = (at("203.0.113.1:5000"), at("[2001:db8::2]:5000"));
        let opened = |told: Told| match told.as_slice() {
            [(_, FromIntroducer::Open(Other { addr, .. }))] => Some(*addr),
            _ => None,
        };
        let both = introductions.meet(
            guest,
            &quic(&[v6, v4]),
            host,
            &quic(&[host_v6, host_v4]),
            SECOND,
        );
        assert_eq!(opened(both), Some(v4));
        let six = introductions.meet(guest, &quic(&[v6, v4]), host, &quic(&[host_v6]), SECOND);
        assert_eq!(opened(six), Some(v6));
        let none = introductions.meet(guest, &quic(&[v6]), host, &quic(&[host_v4]), SECOND);
        assert_eq!(none, [(guest, FromIntroducer::NoWay(host))]);
        assert_eq!(
            introductions.opened(host, guest, &[]),
            [],
            "nothing under way"
        );
    }

    /// Where one of the two is a browser, the asker offers to meet over
    /// WebRTC; a desktop without QUIC cannot be met.
    #[test]
    fn a_browser_is_met_over_webrtc() {
        let (guest, host) = (PeerId::random(), PeerId::random());
        let desktop = quic(&[at("198.51.100.1:4000")]);
        let mut introductions = Introductions::default();
        let browser = Seen::Browser;
        for (guest_seen, host_seen) in [
            (&browser, &desktop),
            (&desktop, &browser),
            (&browser, &browser),
        ] {
            let told = introductions.meet(guest, guest_seen, host, host_seen, SECOND);
            assert_eq!(told, [(guest, FromIntroducer::Offer(host))]);
        }
        let tcp = quic(&[]);
        let told = introductions.meet(guest, &tcp, host, &desktop, SECOND);
        assert_eq!(
            told,
            [(guest, FromIntroducer::NoWay(host))],
            "no QUIC, no browser"
        );
    }

    /// The largest description there may be.
    fn description() -> Description {
        let credential = "x".repeat(Description::CREDENTIAL_MAXIMUM);
        let candidate = Candidate {
            host: "f".repeat(Description::HOST_MAXIMUM),
            port: u16::MAX,
            priority: u32::MAX,
            kind: CandidateKind::ServerReflexive,
        };
        Description {
            fingerprint: [0xff; 32],
            ufrag: credential.clone(),
            pwd: credential,
            setup: Setup::ActPass,
            candidates: vec![candidate; Description::CANDIDATES_MAXIMUM],
        }
    }

    /// An offer goes to the other once the asker was told to make it, an
    /// answer back to the asker once it offered, each once; a description
    /// that does not fit goes nowhere.
    #[test]
    fn an_offer_and_its_answer_are_passed_on_once_in_order() {
        let (guest, host) = (PeerId::random(), PeerId::random());
        let desktop = quic(&[at("198.51.100.1:4000")]);
        let mut introductions = Introductions::default();
        let (offer, answer) = (description(), description());
        assert_eq!(
            introductions.offered(guest, host, offer.clone()),
            [],
            "not asked"
        );
        introductions.meet(guest, &Seen::Browser, host, &desktop, SECOND);
        assert_eq!(
            introductions.answered(host, guest, answer.clone()),
            [],
            "no offer"
        );

        let mut long = offer.clone();
        long.candidates.push(long.candidates[0].clone());
        assert_eq!(
            introductions.offered(guest, host, long),
            [],
            "too many candidates"
        );
        let told = introductions.offered(guest, host, offer.clone());
        let offered = FromIntroducer::Offered {
            peer: guest,
            offer: offer.clone(),
        };
        assert_eq!(told, [(host, offered)]);
        assert_eq!(introductions.offered(guest, host, offer), [], "once");
        assert_eq!(introductions.opened(host, guest, &[]), [], "no punch");
        let told = introductions.answered(host, guest, answer.clone());
        let answered = FromIntroducer::Answered {
            peer: host,
            answer: answer.clone(),
        };
        assert_eq!(told, [(guest, answered)]);
        assert_eq!(introductions.answered(host, guest, answer), [], "once");
    }

    #[test]
    fn a_description_fits_within_its_maximums() {
        assert!(description().fits());
        let mut empty = description();
        empty.ufrag.clear();
        assert!(!empty.fits());
        let mut odd = description();
        odd.pwd = "a\r\nb".into();
        assert!(!odd.fits(), "a line of its own");
        let mut host = description();
        host.candidates[0].host = "a b".into();
        assert!(!host.fits());
        host.candidates[0].host = "f".repeat(Description::HOST_MAXIMUM + 1);
        assert!(!host.fits());
    }

    /// Who waits for a peer that goes is told so, and an introduction too
    /// old is forgotten.
    #[test]
    fn who_waits_for_a_peer_that_goes_is_told_and_an_old_introduction_is_forgotten() {
        let (guest, host, late) = (PeerId::random(), PeerId::random(), PeerId::random());
        let (guest_at, host_at) = (at("198.51.100.1:4000"), at("203.0.113.1:5000"));
        let mut introductions = Introductions::default();
        introductions.meet(guest, &quic(&[guest_at]), host, &quic(&[host_at]), SECOND);
        assert_eq!(
            introductions.gone(host),
            [(guest, FromIntroducer::NoWay(host))]
        );
        assert_eq!(introductions.opened(host, guest, &[]), []);

        introductions.meet(guest, &quic(&[guest_at]), host, &quic(&[host_at]), SECOND);
        introductions.meet(
            late,
            &quic(&[guest_at]),
            host,
            &quic(&[host_at]),
            SECOND + MEETING_LIFETIME,
        );
        assert_eq!(introductions.opened(host, guest, &[]), [], "forgotten");
        assert_eq!(introductions.gone(late), [], "nobody waits for the asker");
    }

    #[test]
    fn only_an_address_of_quic_on_an_ip_is_where_quic_is() {
        for (addr, socket) in [
            (
                "/ip4/198.51.100.1/udp/4000/quic-v1",
                Some("198.51.100.1:4000"),
            ),
            (
                "/ip6/2001:db8::1/udp/4000/quic-v1",
                Some("[2001:db8::1]:4000"),
            ),
            (
                "/ip4/198.51.100.1/udp/4000/quic-v1/p2p/12D3KooWD3eckifWpRn9wQpMG9R9hX3sD158z7EqHWmweQAJU5SA",
                Some("198.51.100.1:4000"),
            ),
            ("/ip4/198.51.100.1/tcp/4000", None),
            ("/ip4/198.51.100.1/tcp/4000/ws", None),
            ("/dns/example.com/udp/4000/quic-v1", None),
            (
                "/webrtc/certhash/uEiDDq4_xNyDorZBH3TlGazyJdOWSwvo4PUo5YHFMrvDE8g",
                None,
            ),
        ] {
            let socket = socket.map(at);
            assert_eq!(quic_socket(&addr.parse().unwrap()), socket, "{addr}");
        }
    }

    /// A peer sends a burst, and then one message every so often; another
    /// peer is not held back by it.
    #[test]
    fn a_peer_is_held_to_a_burst_and_then_to_its_pace() {
        let (peer, other) = (PeerId::random(), PeerId::random());
        let mut limiter = Limiter::default();
        let start = Duration::from_secs(100);
        let allowed = (0..Limiter::BURST * 2)
            .filter(|_| limiter.allows(peer, start))
            .count();
        assert_eq!(allowed, Limiter::BURST as usize);
        assert!(limiter.allows(other, start), "another peer is held back");
        assert!(!limiter.allows(peer, start + Limiter::EVERY / 2));
        assert!(limiter.allows(peer, start + Limiter::EVERY));
        assert!(!limiter.allows(peer, start + Limiter::EVERY));
        let later = start + Limiter::EVERY * 3;
        assert!(limiter.allows(peer, later) && limiter.allows(peer, later));
        assert!(!limiter.allows(peer, later));
        let rested = later + Limiter::EVERY * (Limiter::BURST * 10);
        let allowed = (0..Limiter::BURST * 2)
            .filter(|_| limiter.allows(peer, rested))
            .count();
        assert_eq!(allowed, Limiter::BURST as usize, "no more than a burst");
    }

    /// Every message of the line fits its maximum.
    #[test]
    fn every_message_of_the_line_fits_its_maximum() {
        let peer = PeerId::random();
        let other = Other {
            peer,
            addr: at("[2001:db8:ffff:ffff:ffff:ffff:ffff:ffff]:65535"),
        };
        let to = [
            ToIntroducer::Meet(peer),
            ToIntroducer::Opened {
                peer,
                local: vec![other.addr; LOCAL_MAXIMUM],
            },
            ToIntroducer::Offer {
                peer,
                offer: description(),
            },
            ToIntroducer::Answer {
                peer,
                answer: description(),
            },
        ];
        let from = [
            FromIntroducer::Open(other),
            FromIntroducer::Dial {
                other,
                local: vec![other.addr; LOCAL_MAXIMUM],
            },
            FromIntroducer::Offer(peer),
            FromIntroducer::Offered {
                peer,
                offer: description(),
            },
            FromIntroducer::Answered {
                peer,
                answer: description(),
            },
            FromIntroducer::NoWay(peer),
            FromIntroducer::Outdated(peer),
        ];
        for msg in &to {
            assert!(size(msg) < MESSAGE_MAXIMUM, "{msg:?}");
        }
        for msg in &from {
            assert!(size(msg) < MESSAGE_MAXIMUM, "{msg:?}");
        }
    }

    fn size(msg: &impl Serialize) -> u64 {
        cbor4ii::serde::to_vec(Vec::new(), msg).unwrap().len() as u64
    }
}
