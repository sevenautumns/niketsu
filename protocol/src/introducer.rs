//! Whoever introduces two peers to each other: the relay a guest to the
//! host of its room over their lines, a host two members of its room over
//! the room's streams, in the same order and with the same messages (see
//! [`crate::punch`]). It knows where its own connections see each peer and
//! which of them are browsers, how often a peer has asked, and the
//! introductions under way. Who may meet whom is its caller's to say.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use libp2p::multiaddr::Protocol;
use libp2p::swarm::ConnectionId;
use libp2p::{Multiaddr, PeerId};
use tracing::debug;

use crate::punch::{
    BROWSER_AGENT, FromIntroducer, Introductions, Limiter, Seen, ToIntroducer, Told, quic_socket,
};

/// Why a peer is not introduced to the one it asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The other is not one the asker may meet.
    NoWay,
    /// The other is a niketsu older than the line, which cannot be told to
    /// open its NAT.
    Outdated,
}

#[derive(Debug, Default)]
pub struct Introducer {
    introductions: Introductions,
    limiter: Limiter,
    /// Where each connection of a peer comes from, as this one sees it.
    seen: HashMap<PeerId, HashMap<ConnectionId, Multiaddr>>,
    /// The peers that said in identify that they are browsers.
    browsers: HashSet<PeerId>,
}

/// Whether `addr` is of a WebSocket, which only a browser comes over.
fn is_websocket(addr: &Multiaddr) -> bool {
    addr.iter()
        .any(|part| matches!(part, Protocol::Ws(_) | Protocol::Wss(_)))
}

impl Introducer {
    /// A connection to `peer` opened, which sees it at `remote`.
    pub fn connected(&mut self, peer: PeerId, connection: ConnectionId, remote: &Multiaddr) {
        let seen = self.seen.entry(peer).or_default();
        seen.insert(connection, remote.clone());
    }

    /// A connection to `peer` closed. With its last one, what was known of
    /// the peer is forgotten.
    pub fn closed(&mut self, peer: PeerId, connection: ConnectionId) {
        let Some(seen) = self.seen.get_mut(&peer) else {
            return;
        };
        seen.remove(&connection);
        if seen.is_empty() {
            self.seen.remove(&peer);
            self.browsers.remove(&peer);
            self.limiter.forget(&peer);
        }
    }

    pub fn identified(&mut self, peer: PeerId, agent_version: &str) {
        if agent_version == BROWSER_AGENT {
            self.browsers.insert(peer);
        }
    }

    /// How `peer` is seen: a browser, or where it speaks QUIC. A peer that
    /// came over a WebSocket is a browser before identify says so, which
    /// may come after the peer asked to meet another.
    fn seen(&self, peer: &PeerId) -> Seen {
        let seen = || self.seen.get(peer).into_iter().flat_map(HashMap::values);
        if self.browsers.contains(peer) || seen().any(is_websocket) {
            return Seen::Browser;
        }
        Seen::Quic(seen().filter_map(quic_socket).collect())
    }

    /// `asker` said `msg`. `may_meet` tells whether it may meet the peer it
    /// asks for.
    pub fn heard(
        &mut self,
        asker: PeerId,
        msg: ToIntroducer,
        may_meet: impl FnOnce(&PeerId) -> Result<(), Refused>,
        now: Duration,
    ) -> Told {
        if !self.limiter.allows(asker, now) {
            debug!(%asker, ?msg, "Dropped what a peer said too often");
            return Vec::new();
        }
        match msg {
            ToIntroducer::Meet(other) => {
                let refused = match other == asker {
                    true => Err(Refused::NoWay),
                    false => may_meet(&other),
                };
                if let Err(refused) = refused {
                    debug!(%asker, %other, ?refused, "Asked to meet a peer it may not");
                    return vec![(
                        asker,
                        match refused {
                            Refused::NoWay => FromIntroducer::NoWay(other),
                            Refused::Outdated => FromIntroducer::Outdated(other),
                        },
                    )];
                }
                let (asker_seen, other_seen) = (self.seen(&asker), self.seen(&other));
                debug!(%asker, ?asker_seen, %other, ?other_seen, "Introducing two peers");
                let introductions = &mut self.introductions;
                introductions.meet(asker, &asker_seen, other, &other_seen, now)
            }
            ToIntroducer::Opened { peer, local } => self.introductions.opened(asker, peer, &local),
            ToIntroducer::Offer { peer, offer } => self.introductions.offered(asker, peer, offer),
            ToIntroducer::Answer { peer, answer } => {
                self.introductions.answered(asker, peer, answer)
            }
        }
    }

    /// `peer` can be met no longer: it left the room, or its line ended.
    /// Who waits to meet it is told so.
    pub fn gone(&mut self, peer: PeerId) -> Told {
        self.introductions.gone(peer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::punch::Other;

    const SECOND: Duration = Duration::from_secs(1);

    fn quic(addr: &str) -> Multiaddr {
        format!("/ip4/{addr}/udp/4000/quic-v1").parse().unwrap()
    }

    /// Two members meet where the host's connections see them, and a member
    /// is introduced only to another member.
    #[test]
    fn a_member_is_introduced_to_another_where_the_host_sees_it() {
        let (alice, bob, stranger) = (PeerId::random(), PeerId::random(), PeerId::random());
        let mut introducer = Introducer::default();
        introducer.connected(alice, ConnectionId::new_unchecked(1), &quic("198.51.100.1"));
        introducer.connected(bob, ConnectionId::new_unchecked(2), &quic("203.0.113.1"));
        let members = |peer: &PeerId| match [alice, bob].contains(peer) {
            true => Ok(()),
            false => Err(Refused::NoWay),
        };

        let told = introducer.heard(alice, ToIntroducer::Meet(bob), members, SECOND);
        let open = Other {
            peer: alice,
            addr: "198.51.100.1:4000".parse().unwrap(),
        };
        assert_eq!(told, [(bob, FromIntroducer::Open(open))]);
        let opened = ToIntroducer::Opened {
            peer: alice,
            local: Vec::new(),
        };
        let told = introducer.heard(bob, opened, members, SECOND);
        let other = Other {
            peer: bob,
            addr: "203.0.113.1:4000".parse().unwrap(),
        };
        let local = Vec::new();
        assert_eq!(told, [(alice, FromIntroducer::Dial { other, local })]);

        let told = introducer.heard(alice, ToIntroducer::Meet(stranger), members, SECOND);
        assert_eq!(told, [(alice, FromIntroducer::NoWay(stranger))]);
        let told = introducer.heard(alice, ToIntroducer::Meet(alice), members, SECOND);
        assert_eq!(told, [(alice, FromIntroducer::NoWay(alice))]);
    }

    /// A browser is met over WebRTC, and a member the host sees over a
    /// connection that is not QUIC alone cannot be met.
    #[test]
    fn a_browser_is_offered_to_and_a_member_without_quic_is_no_way() {
        let (alice, bob, carol) = (PeerId::random(), PeerId::random(), PeerId::random());
        let mut introducer = Introducer::default();
        introducer.connected(alice, ConnectionId::new_unchecked(1), &quic("198.51.100.1"));
        introducer.identified(bob, BROWSER_AGENT);
        let tcp = "/ip4/203.0.113.1/tcp/4000".parse().unwrap();
        introducer.connected(carol, ConnectionId::new_unchecked(2), &tcp);
        let members = |_: &PeerId| Ok(());

        let told = introducer.heard(alice, ToIntroducer::Meet(bob), members, SECOND);
        assert_eq!(told, [(alice, FromIntroducer::Offer(bob))]);
        let told = introducer.heard(alice, ToIntroducer::Meet(carol), members, SECOND);
        assert_eq!(told, [(alice, FromIntroducer::NoWay(carol))]);

        introducer.closed(alice, ConnectionId::new_unchecked(1));
        let told = introducer.heard(alice, ToIntroducer::Meet(carol), members, SECOND);
        assert_eq!(
            told,
            [(alice, FromIntroducer::NoWay(carol))],
            "alice is seen nowhere"
        );
    }

    /// Who waits for a member that leaves is told so.
    #[test]
    fn who_waits_for_a_member_that_leaves_is_told() {
        let (alice, bob) = (PeerId::random(), PeerId::random());
        let mut introducer = Introducer::default();
        introducer.connected(alice, ConnectionId::new_unchecked(1), &quic("198.51.100.1"));
        introducer.connected(bob, ConnectionId::new_unchecked(2), &quic("203.0.113.1"));
        introducer.heard(alice, ToIntroducer::Meet(bob), |_| Ok(()), SECOND);
        assert_eq!(introducer.gone(bob), [(alice, FromIntroducer::NoWay(bob))]);
    }

    /// A peer that came over a WebSocket is a browser though identify has
    /// not said so yet; one that says so is one until its last connection
    /// closes, also when it left the room meanwhile.
    #[test]
    fn a_peer_over_a_websocket_is_a_browser_before_it_says_so() {
        let (alice, bob) = (PeerId::random(), PeerId::random());
        let mut introducer = Introducer::default();
        let (first, second) = (
            ConnectionId::new_unchecked(1),
            ConnectionId::new_unchecked(2),
        );
        introducer.connected(alice, first, &quic("198.51.100.1"));
        let websocket = "/ip4/203.0.113.1/tcp/4000/ws".parse().unwrap();
        introducer.connected(bob, second, &websocket);
        let told = introducer.heard(bob, ToIntroducer::Meet(alice), |_| Ok(()), SECOND);
        assert_eq!(told, [(bob, FromIntroducer::Offer(alice))]);

        introducer.closed(bob, second);
        introducer.connected(bob, second, &quic("203.0.113.1"));
        introducer.identified(bob, BROWSER_AGENT);
        introducer.gone(bob);
        let told = introducer.heard(alice, ToIntroducer::Meet(bob), |_| Ok(()), SECOND);
        assert_eq!(
            told,
            [(alice, FromIntroducer::Offer(bob))],
            "bob left the room"
        );
        introducer.closed(bob, second);
        introducer.connected(bob, second, &quic("203.0.113.1"));
        let told = introducer.heard(alice, ToIntroducer::Meet(bob), |_| Ok(()), SECOND);
        assert!(matches!(told[..], [(peer, FromIntroducer::Open(_))] if peer == bob));
    }

    /// Whoever introduces says why a peer may not meet another.
    #[test]
    fn a_peer_is_told_why_it_may_not_meet_another() {
        let (alice, bob) = (PeerId::random(), PeerId::random());
        let mut introducer = Introducer::default();
        let told = introducer.heard(
            alice,
            ToIntroducer::Meet(bob),
            |_| Err(Refused::NoWay),
            SECOND,
        );
        assert_eq!(told, [(alice, FromIntroducer::NoWay(bob))]);
        let outdated = |_: &PeerId| Err(Refused::Outdated);
        let told = introducer.heard(alice, ToIntroducer::Meet(bob), outdated, SECOND);
        assert_eq!(told, [(alice, FromIntroducer::Outdated(bob))]);
    }
}
