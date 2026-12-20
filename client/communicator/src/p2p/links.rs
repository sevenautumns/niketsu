//! Which connections exist to which peer.
//!
//! A peer is *linked* once a connection to it exists. Every connection is a
//! direct one: the relay introduces peers but carries nothing between them.

use std::collections::{HashMap, HashSet};

use libp2p::PeerId;
use libp2p::swarm::ConnectionId;

/// What a new connection means for the link to its peer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    /// The first connection: the peer is linked from here on.
    Linked,
    /// One more connection to a linked peer.
    AnotherDirect,
}

/// What a closed connection means for the link to its peer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Closed {
    /// The last connection: the peer is no longer linked.
    Unlinked,
    /// The link is what it was.
    Unchanged,
}

#[derive(Debug, Default)]
pub(super) struct Links(HashMap<PeerId, HashSet<ConnectionId>>);

impl Links {
    pub(super) fn opened(&mut self, peer: PeerId, id: ConnectionId) -> Opened {
        let connections = self.0.entry(peer).or_default();
        let first = connections.is_empty();
        connections.insert(id);
        match first {
            true => Opened::Linked,
            false => Opened::AnotherDirect,
        }
    }

    pub(super) fn closed(&mut self, peer: PeerId, id: ConnectionId) -> Closed {
        let Some(connections) = self.0.get_mut(&peer) else {
            return Closed::Unchanged;
        };
        if !connections.remove(&id) {
            return Closed::Unchanged;
        }
        if !connections.is_empty() {
            return Closed::Unchanged;
        }
        self.0.remove(&peer);
        Closed::Unlinked
    }

    pub(super) fn is_linked(&self, peer: &PeerId) -> bool {
        self.0.contains_key(peer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(id: usize) -> ConnectionId {
        ConnectionId::new_unchecked(id)
    }

    #[test]
    fn a_peer_is_linked_from_its_first_connection_until_its_last_closes() {
        let peer = PeerId::random();
        let mut links = Links::default();
        assert!(!links.is_linked(&peer));
        assert_eq!(links.opened(peer, conn(0)), Opened::Linked);
        assert_eq!(links.opened(peer, conn(1)), Opened::AnotherDirect);
        assert!(links.is_linked(&peer));
        assert_eq!(links.closed(peer, conn(0)), Closed::Unchanged);
        assert_eq!(links.closed(peer, conn(0)), Closed::Unchanged, "once");
        assert!(links.is_linked(&peer));
        assert_eq!(links.closed(peer, conn(1)), Closed::Unlinked);
        assert!(!links.is_linked(&peer));
        assert_eq!(links.closed(peer, conn(1)), Closed::Unchanged);
    }
}
