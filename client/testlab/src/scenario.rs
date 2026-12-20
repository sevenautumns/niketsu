//! Scenarios written once for every network: each takes the homes it
//! places its peers in, so that the wire's tests run it on loopback and the
//! lab's behind routers.

use std::time::Duration;

use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui;

use crate::{Home, Peer, eventually};

/// What a client is told that reaches no host directly.
pub const UNREACHABLE: &str = "Could not establish a direct connection to the host.";

/// What a client is told whose connection to its host ended.
pub const HOST_LOST: &str = "Lost the connection to the host.";

/// What a host is told whose connection to the relay ended, and with it
/// its room there.
pub const RELAY_LOST: &str = "Lost the connection to the relay.";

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

/// The user of `peer` adds `videos` to the playlist and plays `video`.
pub fn select(peer: &Peer, videos: &[&str], video: &str) {
    peer.ui.act(ui::PlaylistChange::Add {
        videos: videos.iter().copied().map(Video::from).collect(),
        after: None,
    });
    peer.ui.act(ui::VideoChange {
        video: Video::from(video),
    });
}

/// A selection, a seek and a pause by one peer reach the other, in both
/// directions: the host's travel in its states, the client's as requests
/// to the host. Alice stands in `alices` and hosts, bob in `bobs`.
pub async fn playback_control_reaches_the_other_peer(alices: &Home, bobs: &Home) {
    let alice = alices
        .desktop("alice", &["ep1", "ep2"])
        .await
        .hosting()
        .await;
    let bob = bobs.desktop("bob", &["ep1", "ep2"]).await;
    eventually("alice sees bob", || {
        alice.ui.state().user_names() == ["alice", "bob"]
    })
    .await;

    select(&alice, &["ep1", "ep2"], "ep1");
    eventually("bob loads alice's selection", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    eventually("bob has alice's playlist", || {
        bob.ui.state().playlist == Playlist::from_iter(["ep1", "ep2"])
    })
    .await;

    alice.player.start();
    eventually("bob plays", || !bob.player.state().paused).await;

    // the room plays on from the seek, and the players here stand still:
    // alice is put where the room is, at the seek or shortly after it
    bob.player.seek(Duration::from_secs(300));
    eventually("alice follows bob's seek", || {
        let position = alice.player.state().position;
        (Duration::from_secs(300)..Duration::from_secs(360)).contains(&position)
    })
    .await;

    bob.player.pause();
    eventually("alice pauses with bob", || alice.player.state().paused).await;
}
