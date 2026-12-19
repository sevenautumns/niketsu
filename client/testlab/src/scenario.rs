//! Scenarios written once for every network: each takes the homes it
//! places its peers in, so that the wire's tests run it on loopback and the
//! lab's behind routers.

use crate::{Home, Peer, eventually};

/// What a client is told that reaches no host directly.
pub const UNREACHABLE: &str = "Could not establish a direct connection to the host";

/// Each of `peers` sees the users of `names`, and the first as their host.
pub async fn all_see(peers: &[&Peer], names: &[&str]) {
    for peer in peers {
        eventually(&format!("{} sees everyone", peer.name()), || {
            peer.ui.state().user_names() == names
        })
        .await;
        eventually(&format!("{} sees who hosts", peer.name()), || {
            peer.ui.state().host_names() == [names[0]]
        })
        .await;
    }
}

/// Who joins a room.
#[derive(Debug, Clone, Copy)]
pub enum Joiner {
    Desktop,
    /// A peer in a browser's place, see [`Home::browser`](crate::Home::browser).
    Browser,
}

/// The first peer hosts the room, the next one joins it, each from the
/// home it is given (or both from one), and both end up with the same user
/// list, in which the first is the host.
pub async fn two_peers_meet_in_a_room(alices: &Home, bobs: &Home, joiner: Joiner) {
    let alice = alices.desktop("alice", &[]).await.hosting().await;
    let bob = match joiner {
        Joiner::Desktop => bobs.desktop("bob", &[]).await,
        Joiner::Browser => bobs.browser("bob", vec![]).await,
    };
    eventually("bob joins as a client", || {
        bob.ui.state().hosts() == Some(false)
    })
    .await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
}
