//! The host introduces the members of its room to each other, as the relay
//! introduces a guest to its host: over the room's streams, in the same
//! order and with the same messages (see [`niketsu_protocol::punch`]), and
//! with where the host's own connections see each member.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use libp2p::swarm::ConnectionId;
use libp2p::{Multiaddr, PeerId};
use niketsu_protocol::punch::{
    BROWSER_AGENT, FromRelay, Introductions, Limiter, Seen, ToRelay, Told, quic_socket,
};
use tracing::debug;

/// What the host knows to introduce its members.
#[derive(Debug, Default)]
pub(crate) struct Introducer {
    introductions: Introductions,
    limiter: Limiter,
    /// Where the host's direct connections see each peer.
    seen: HashMap<PeerId, HashMap<ConnectionId, Multiaddr>>,
    /// The peers that said in identify that they are browsers.
    browsers: HashSet<PeerId>,
}

impl Introducer {
    /// A direct connection to `peer` opened, which sees it at `remote`.
    pub(super) fn connected(&mut self, peer: PeerId, connection: ConnectionId, remote: &Multiaddr) {
        let seen = self.seen.entry(peer).or_default();
        seen.insert(connection, remote.clone());
    }

    pub(super) fn closed(&mut self, peer: PeerId, connection: ConnectionId) {
        if let Some(seen) = self.seen.get_mut(&peer) {
            seen.remove(&connection);
            if seen.is_empty() {
                self.seen.remove(&peer);
            }
        }
    }

    pub(super) fn identified(&mut self, peer: PeerId, agent_version: &str) {
        if agent_version == BROWSER_AGENT {
            self.browsers.insert(peer);
        }
    }

    fn seen(&self, peer: &PeerId) -> Seen {
        if self.browsers.contains(peer) {
            return Seen::Browser;
        }
        let seen = self.seen.get(peer).into_iter().flat_map(HashMap::values);
        Seen::Quic(seen.filter_map(quic_socket).collect())
    }

    /// The member `asker` said `msg`. `is_member` tells who else is one.
    pub(super) fn heard(
        &mut self,
        asker: PeerId,
        msg: ToRelay,
        is_member: impl Fn(&PeerId) -> bool,
        now: Duration,
    ) -> Told {
        if !self.limiter.allows(asker, now) {
            debug!(%asker, ?msg, "A member asks to be introduced too often");
            return Vec::new();
        }
        match msg {
            ToRelay::Meet(other) if other == asker || !is_member(&other) => {
                debug!(%asker, %other, "Asked to meet a peer that is no other member");
                vec![(asker, FromRelay::NoWay(other))]
            }
            ToRelay::Meet(other) => {
                let (asker_seen, other_seen) = (self.seen(&asker), self.seen(&other));
                debug!(%asker, ?asker_seen, %other, ?other_seen, "Introducing two members");
                let introductions = &mut self.introductions;
                introductions.meet(asker, &asker_seen, other, &other_seen, now)
            }
            ToRelay::Opened { peer, local } => self.introductions.opened(asker, peer, &local),
            ToRelay::Offer { peer, offer } => self.introductions.offered(asker, peer, offer),
            ToRelay::Answer { peer, answer } => self.introductions.answered(asker, peer, answer),
        }
    }

    /// `peer` left the room: who waits to meet it is told so.
    pub(super) fn gone(&mut self, peer: PeerId) -> Told {
        self.limiter.forget(&peer);
        self.browsers.remove(&peer);
        self.introductions.gone(peer)
    }
}

#[cfg(test)]
mod tests {
    use niketsu_protocol::punch::Other;

    use super::*;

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
        let members = |peer: &PeerId| [alice, bob].contains(peer);

        let told = introducer.heard(alice, ToRelay::Meet(bob), members, SECOND);
        let open = Other {
            peer: alice,
            addr: "198.51.100.1:4000".parse().unwrap(),
        };
        assert_eq!(told, [(bob, FromRelay::Open(open))]);
        let opened = ToRelay::Opened {
            peer: alice,
            local: Vec::new(),
        };
        let told = introducer.heard(bob, opened, members, SECOND);
        let other = Other {
            peer: bob,
            addr: "203.0.113.1:4000".parse().unwrap(),
        };
        let local = Vec::new();
        assert_eq!(told, [(alice, FromRelay::Dial { other, local })]);

        let told = introducer.heard(alice, ToRelay::Meet(stranger), members, SECOND);
        assert_eq!(told, [(alice, FromRelay::NoWay(stranger))]);
        let told = introducer.heard(alice, ToRelay::Meet(alice), members, SECOND);
        assert_eq!(told, [(alice, FromRelay::NoWay(alice))]);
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
        let members = |_: &PeerId| true;

        let told = introducer.heard(alice, ToRelay::Meet(bob), members, SECOND);
        assert_eq!(told, [(alice, FromRelay::Offer(bob))]);
        let told = introducer.heard(alice, ToRelay::Meet(carol), members, SECOND);
        assert_eq!(told, [(alice, FromRelay::NoWay(carol))]);

        introducer.closed(alice, ConnectionId::new_unchecked(1));
        let told = introducer.heard(alice, ToRelay::Meet(carol), members, SECOND);
        assert_eq!(
            told,
            [(alice, FromRelay::NoWay(carol))],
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
        introducer.heard(alice, ToRelay::Meet(bob), |_| true, SECOND);
        assert_eq!(introducer.gone(bob), [(alice, FromRelay::NoWay(bob))]);
    }
}
