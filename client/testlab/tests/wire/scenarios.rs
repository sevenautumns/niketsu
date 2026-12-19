//! Scenarios. Each test name is one sentence of what the transport carries.

use std::time::Duration;

use niketsu_core::file_database::FileEntry;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::stream::ReadError;
use niketsu_core::ui;
use niketsu_testlab::{Forwarder, Net, Peer, eventually};

/// What a viewer is told when the stream its player reads fails.
const STREAM_FAILED: &str = "The stream of the video failed";

/// The user of `peer` adds `videos` to the playlist and plays `video`.
pub(crate) fn select(peer: &Peer, videos: &[&str], video: &str) {
    peer.ui.act(ui::PlaylistChange::Add {
        videos: videos.iter().copied().map(Video::from).collect(),
        after: None,
    });
    peer.ui.act(ui::VideoChange {
        video: Video::from(video),
    });
}

/// The first peer at the relay hosts the room, the second one joins it, and
/// both end up with the same user list, in which the first is the host.
#[tokio::test(flavor = "multi_thread")]
async fn two_peers_meet_in_a_room() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop("bob", &[]).await;

    eventually("bob joins as a client", || {
        bob.ui.state().hosts() == Some(false)
    })
    .await;
    for (name, peer) in [("alice", &alice), ("bob", &bob)] {
        eventually(&format!("{name} sees both users"), || {
            peer.ui.state().user_names() == ["alice", "bob"]
        })
        .await;
        eventually(&format!("{name} sees that alice hosts"), || {
            peer.ui.state().host_names() == ["alice"]
        })
        .await;
    }
}

/// Between two NATs a hole punch only gets through to the port the relay saw
/// the other peer at. Peers on one machine also meet without it, so the
/// scenario asks whether the punch went there, in both directions.
#[tokio::test(flavor = "multi_thread")]
async fn a_hole_punch_goes_to_the_port_a_nat_opened() {
    let net = Net::loopback().await;
    let (alices, bobs) = (
        Forwarder::before(net.relay()).await,
        Forwarder::before(net.relay()).await,
    );
    let _alice = alices.home().desktop("alice", &[]).await.hosting().await;
    let _bob = bobs.home().desktop("bob", &[]).await;

    eventually("bob punches to alice's NAT", || alices.knocked()).await;
    eventually("alice punches to bob's NAT", || bobs.knocked()).await;
}

/// A peer with the wrong password is told so once and stays out of the
/// room instead of asking the relay again.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_keeps_a_peer_out() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let mallory = net.home().desktop_with_password("mallory", "guess").await;

    let denials = || {
        mallory
            .ui
            .state()
            .messages
            .iter()
            .filter(|m| m.contains("Wrong password"))
            .count()
    };
    eventually("mallory is told of the wrong password", || denials() > 0).await;
    // The one wait for something not to happen: a retry would come within
    // a few reconnect intervals.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(denials(), 1, "mallory asked the relay again");
    assert_eq!(mallory.ui.state().hosts(), None);
    assert_eq!(alice.ui.state().user_names(), ["alice"]);
}

/// A selection, a seek and a pause by one peer reach the other, in both
/// directions: the host's travel in its states, the client's as requests
/// to the host.
#[tokio::test(flavor = "multi_thread")]
async fn playback_control_reaches_the_other_peer() {
    let net = Net::loopback().await;
    let alice = net
        .home()
        .desktop("alice", &["ep1", "ep2"])
        .await
        .hosting()
        .await;
    let bob = net.home().desktop("bob", &["ep1", "ep2"]).await;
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

/// Alice hosts, bob and carol are her clients, each seeing all three.
async fn three_in_a_room(net: &Net) -> [Peer; 3] {
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop("bob", &[]).await;
    let carol = net.home().desktop("carol", &[]).await;
    for peer in [&alice, &bob, &carol] {
        eventually(&format!("{} sees everyone", peer.name()), || {
            peer.ui.state().user_names() == ["alice", "bob", "carol"]
        })
        .await;
    }
    [alice, bob, carol]
}

/// Every peer shows `line` exactly once, its author included.
pub(crate) async fn everyone_shows_once(peers: &[Peer], line: &str) {
    let count = |peer: &Peer| {
        peer.ui
            .state()
            .messages
            .iter()
            .filter(|m| *m == line)
            .count()
    };
    for peer in peers {
        eventually(&format!("{} shows {line:?}", peer.name()), || {
            count(peer) > 0
        })
        .await;
    }
    // The one other wait for something not to happen: a second copy would
    // be on its way already.
    tokio::time::sleep(Duration::from_secs(1)).await;
    for peer in peers {
        assert_eq!(
            count(peer),
            1,
            "{} shows {line:?} more than once",
            peer.name()
        );
    }
}

/// A client's chat line reaches the host and the other client once each,
/// and its author shows it once, from the moment it was sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_clients_chat_line_reaches_everyone_once() {
    let net = Net::loopback().await;
    let peers = three_in_a_room(&net).await;
    peers[1].ui.say("hello from bob");
    everyone_shows_once(&peers, "hello from bob").await;
}

/// The host's chat line reaches every client once.
#[tokio::test(flavor = "multi_thread")]
async fn the_hosts_chat_line_reaches_everyone_once() {
    let net = Net::loopback().await;
    let peers = three_in_a_room(&net).await;
    peers[0].ui.say("hello from alice");
    everyone_shows_once(&peers, "hello from alice").await;
}

/// Whoever joins a running session is brought to the host's playlist, video
/// and position.
#[tokio::test(flavor = "multi_thread")]
async fn late_joiner_catches_up_with_the_host() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &["ep1"]).await.hosting().await;
    select(&alice, &["ep1"], "ep1");
    eventually("alice has the video loaded", || {
        alice.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    alice.player.seek(Duration::from_secs(600));

    let bob = net.home().desktop("bob", &["ep1"]).await;
    eventually("bob is where alice is", || {
        let player = bob.player.state();
        player.video == Some(Video::from("ep1")) && player.position == Duration::from_secs(600)
    })
    .await;
    eventually("bob has alice's playlist", || {
        bob.ui.state().playlist == Playlist::from_iter(["ep1"])
    })
    .await;
}

/// A peer without the file plays it from the peer that shares it: what its
/// player reads is the shared file, byte for byte.
#[tokio::test(flavor = "multi_thread")]
async fn shared_file_streams_to_a_peer_without_it() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net
        .home()
        .desktop_with_files("alice", ep1.files())
        .await
        .hosting()
        .await;
    let bob = net.home().desktop("bob", &[]).await;
    eventually("alice sees bob", || {
        alice.ui.state().user_names() == ["alice", "bob"]
    })
    .await;

    select(&alice, &["ep1"], "ep1");
    ep1.stream(&alice, &bob).await;
}

/// Two clients share a file without the host having it: the host only
/// bridges their hole punch, the bytes travel between the two directly.
#[tokio::test(flavor = "multi_thread")]
async fn shared_file_streams_between_two_clients() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop_with_files("bob", ep1.files()).await;
    let carol = net.home().desktop("carol", &[]).await;
    eventually("alice sees everyone", || {
        alice.ui.state().user_names() == ["alice", "bob", "carol"]
    })
    .await;

    select(&alice, &["ep1"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    ep1.stream(&bob, &carol).await;
}

/// A user who stops sharing no longer shows as offering the video, for
/// anyone, and a request after that asks nobody.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_the_share_withdraws_the_offer_for_everyone() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop_with_files("bob", ep1.files()).await;
    let carol = net.home().desktop("carol", &[]).await;
    eventually("alice sees everyone", || {
        alice.ui.state().user_names() == ["alice", "bob", "carol"]
    })
    .await;
    select(&alice, &["ep1"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;

    bob.ui.act(ui::FileShareChange {});
    for peer in [&alice, &bob, &carol] {
        eventually(&format!("{} sees bob offering", peer.name()), || {
            peer.ui.state().offering() == ["bob"]
        })
        .await;
    }
    bob.ui.act(ui::FileShareChange {});
    for peer in [&alice, &bob, &carol] {
        eventually(&format!("{} sees no offer", peer.name()), || {
            peer.ui.state().offering().is_empty()
        })
        .await;
    }
    assert!(!bob.ui.state().video_share);

    carol.ui.act(ui::FileRequest {});
    eventually("carol is told nobody offers it", || {
        let no_provider = |m: &String| m.contains("Nobody in the room shares this video");
        carol.ui.state().messages.iter().any(no_provider)
    })
    .await;
    assert_eq!(carol.player.state().source, None);
}

/// A new selection ends the stream of the old video: the viewer's player
/// is given the stream no longer, and the viewer hears nothing more of the
/// old provider, also when that provider leaves.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_selection_ends_the_stream_quietly() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop_with_files("bob", ep1.files()).await;
    let carol = net.home().desktop("carol", &[]).await;
    eventually("alice sees everyone", || {
        alice.ui.state().user_names() == ["alice", "bob", "carol"]
    })
    .await;
    select(&alice, &["ep1", "ep2"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    // carol plays the stream: her player reads it, over a direct link to bob
    ep1.stream(&bob, &carol).await;

    alice.ui.act(ui::VideoChange {
        video: Video::from("ep2"),
    });
    eventually("carol's player holds the stream no longer", || {
        carol.player.state().source.is_none()
    })
    .await;
    eventually("bob's offer went with the selection", || {
        carol.ui.state().offering().is_empty()
    })
    .await;

    drop(bob);
    eventually("bob leaves the room", || {
        alice.ui.state().user_names() == ["alice", "carol"]
    })
    .await;
    // The one wait for something not to happen: carol's connection to bob
    // closes along with his to the host.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let told = |line: &String| line.contains(STREAM_FAILED);
    assert!(
        !carol.ui.state().messages.iter().any(told),
        "carol heard of a stream she no longer plays"
    );
}

/// A client that joins after another one started offering the video learns
/// of the offer from the room and streams the file from that client.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_joiner_streams_from_the_client_that_offers_the_video() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop_with_files("bob", ep1.files()).await;
    eventually("alice sees bob", || {
        alice.ui.state().user_names() == ["alice", "bob"]
    })
    .await;
    select(&alice, &["ep1"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    bob.ui.act(ui::FileShareChange {});
    eventually("alice sees bob offering it", || {
        alice.ui.state().offering() == ["bob"]
    })
    .await;

    let carol = net.home().desktop("carol", &[]).await;
    ep1.request(&bob, &carol).await;
    let received = carol.read_stream().await.unwrap();
    assert!(received == ep1.content, "the stream differs from the file");
}

/// When the peer that shares a file leaves, a read of the peer playing it
/// fails instead of waiting for chunks nobody will send, and the viewer is
/// told so once.
#[tokio::test(flavor = "multi_thread")]
async fn stream_ends_when_its_provider_leaves() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop_with_files("bob", ep1.files()).await;
    let carol = net.home().desktop("carol", &[]).await;
    eventually("alice sees everyone", || {
        alice.ui.state().user_names() == ["alice", "bob", "carol"]
    })
    .await;

    select(&alice, &["ep1"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    // carol plays the stream: her player reads it, over a direct link to bob
    ep1.stream(&bob, &carol).await;
    let told = || {
        let failed = |line: &&String| line.contains(STREAM_FAILED);
        carol.ui.state().messages.iter().filter(failed).count()
    };

    assert_eq!(told(), 0);

    drop(bob);
    assert_eq!(carol.read_stream().await, Err(ReadError::Failed));
    eventually("carol hears that the stream failed", || told() == 1).await;
    eventually("bob's offer left with him", || {
        carol.ui.state().offering().is_empty()
    })
    .await;
    assert_eq!(carol.player.state().source, None);
    assert_eq!(told(), 1);
}

/// A playlist of `len` episodes with names as long as a release's: 100
/// bytes each, half a megabyte for 5,000 of them.
fn long_playlist(len: usize) -> Playlist {
    let name = |i: usize| {
        format!(
            "[Release Group] A Fairly Long Series Title S{:02}E{:03} - The Episode Title (1080p BluRay x265 10bit).mkv",
            i / 100,
            i % 100
        )
    };
    let names: Vec<String> = (0..len).map(name).collect();
    names.iter().map(String::as_str).collect()
}

/// A playlist of half a megabyte reaches every member, edits of it travel
/// both ways, a joiner is greeted with it, and the room's states and
/// heartbeats keep flowing beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_with_5000_episodes_keeps_working() {
    let playlist = long_playlist(5_000);
    let first = playlist.get(0).unwrap().clone();
    let net = Net::loopback().await;
    let alice = net
        .home()
        .desktop("alice", &[first.as_str()])
        .await
        .hosting()
        .await;
    let bob = net.home().desktop("bob", &[first.as_str()]).await;
    eventually("alice sees bob", || {
        alice.ui.state().user_names() == ["alice", "bob"]
    })
    .await;

    alice.ui.act(ui::PlaylistChange::Add {
        videos: playlist.iter().cloned().collect(),
        after: None,
    });
    alice.ui.act(ui::VideoChange {
        video: first.clone(),
    });
    eventually("bob has alice's playlist", || {
        bob.ui.state().playlist == playlist
    })
    .await;
    eventually("bob loads alice's selection", || {
        bob.player.state().video == Some(first.clone())
    })
    .await;

    alice.player.seek(Duration::from_secs(600));
    eventually("bob follows alice's seek", || {
        bob.player.state().position == Duration::from_secs(600)
    })
    .await;
    // only a heartbeat brings bob back once his player went its own way
    bob.player.drift(Duration::from_secs(700));
    eventually("a heartbeat brings bob back to alice", || {
        bob.player.state().position == Duration::from_secs(600)
    })
    .await;

    let mut edited = playlist.clone();
    let last = [edited.get(edited.len() - 1).unwrap().clone()];
    edited.remove(&last);
    bob.ui.act(ui::PlaylistChange::Remove(last.into()));
    eventually("alice has bob's edit", || {
        alice.ui.state().playlist == edited
    })
    .await;
    eventually("bob shows the room's playlist", || {
        bob.ui.state().playlist == edited
    })
    .await;

    let carol = net.home().desktop("carol", &[first.as_str()]).await;
    eventually("carol is greeted with the playlist", || {
        carol.ui.state().playlist == edited
    })
    .await;
    eventually("carol is where alice is", || {
        carol.player.state().position == Duration::from_secs(600)
    })
    .await;
}

/// The video "ep1" as a file on disk: several chunks long, the last of them
/// not a full one.
pub(crate) struct Episode {
    dir: tempfile::TempDir,
    content: Vec<u8>,
}

impl Episode {
    pub(crate) fn on_disk() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let content: Vec<u8> = (0..1_300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.path().join("ep1"), &content).unwrap();
        Self { dir, content }
    }

    /// The file database of a peer that has the episode.
    pub(crate) fn files(&self) -> Vec<FileEntry> {
        vec![FileEntry::new(
            "ep1".into(),
            self.dir.path().join("ep1"),
            None,
        )]
    }

    /// `provider` shares the selected episode, `viewer` requests it and
    /// reads it like its player would.
    pub(crate) async fn stream(&self, provider: &Peer, viewer: &Peer) {
        provider.ui.act(ui::FileShareChange {});
        self.request(provider, viewer).await;
        let received = viewer.read_stream().await.unwrap();
        assert_eq!(received.len(), self.content.len());
        assert!(received == self.content, "the stream differs from the file");
    }

    /// `viewer` sees `provider` offering the selected episode and requests
    /// it, which gives its player the stream.
    async fn request(&self, provider: &Peer, viewer: &Peer) {
        eventually(
            "the viewer sees the provider offering its selection",
            || {
                viewer.ui.state().playing_video == Some(Video::from("ep1"))
                    && viewer.ui.state().offering() == [provider.name()]
            },
        )
        .await;

        viewer.ui.act(ui::FileRequest {});
        eventually("the viewer's player is given the stream", || {
            viewer.player.state().source.is_some()
        })
        .await;
    }
}
