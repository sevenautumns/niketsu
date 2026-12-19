//! A browser in the room: it meets every other peer over WebRTC, and the
//! relay only introduces them. A native peer stands in its place, which
//! listens nowhere and punches no holes.

use std::time::Duration;

use niketsu_core::playlist::Video;
use niketsu_testlab::{Net, Peer, Relay, by_name, eventually, offers_to, within};

use crate::scenarios::{Episode, everyone_shows_once, select};

/// A circuit nobody needs closes after 10 s by itself, one a peer closes
/// at once.
const CLOSED_AT_ONCE: Duration = Duration::from_secs(5);

/// What a client is told that reaches no host.
const UNREACHABLE: &str = "Could not establish a direct connection to the host";

/// Whether `peer` was told `what`.
fn told(peer: &Peer, what: &str) -> bool {
    peer.ui.state().messages.iter().any(|m| m == what)
}

/// Each of `peers` sees the users of `names`, and the first as their host.
async fn all_see(peers: &[&Peer], names: &[&str]) {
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

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_joins_a_desktops_room_and_no_circuit_stays() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().browser("bob", vec![]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    within(CLOSED_AT_ONCE, "the circuit closes", || {
        net.relay().circuits() == 0
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_desktop_joins_a_browsers_room_and_no_circuit_stays() {
    let net = Net::loopback().await;
    let alice = net.home().browser("alice", vec![]).await.hosting().await;
    let bob = net.home().desktop("bob", &[]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    within(CLOSED_AT_ONCE, "the circuit closes", || {
        net.relay().circuits() == 0
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_browsers_meet() {
    let net = Net::loopback().await;
    let alice = net.home().browser("alice", vec![]).await.hosting().await;
    let bob = net.home().browser("bob", vec![]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
}

/// Two desktops punch holes as they always did: neither offers to the
/// other. The browser that joins them offers to its host, which shows that
/// an offer is seen.
#[tokio::test(flavor = "multi_thread")]
async fn two_desktops_make_each_other_no_offer() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().desktop("bob", &[]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    let carol = net.home().browser("carol", vec![]).await;
    all_see(&[&alice, &bob, &carol], &["alice", "bob", "carol"]).await;
    assert_eq!(offers_to(&alice), 1, "offers to alice, the browser's alone");
    assert_eq!(offers_to(&bob), 0, "offers to bob");
}

/// Without STUN a browser offers the addresses of its own network, which
/// is all two peers on one machine need.
#[tokio::test(flavor = "multi_thread")]
async fn a_relay_that_tells_no_stun_server_leaves_a_browser_its_network() {
    let net = Net::loopback_with(Relay::without_stun).await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().browser("bob", vec![]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
}

/// Chat and playback go both ways between a browser and the desktops of a
/// room, whoever hosts it.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_and_two_desktops_share_a_room() {
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &["ep1"]).await.hosting().await;
    let bob = net.home().browser("bob", by_name(&["ep1"])).await;
    let carol = net.home().desktop("carol", &["ep1"]).await;
    all_see(&[&alice, &bob, &carol], &["alice", "bob", "carol"]).await;

    let peers = [alice, bob, carol];
    peers[1].ui.say("hello from bob");
    everyone_shows_once(&peers, "hello from bob").await;
    peers[2].ui.say("hello from carol");
    everyone_shows_once(&peers, "hello from carol").await;

    let [alice, bob, carol] = &peers;
    select(alice, &["ep1"], "ep1");
    eventually("bob loads alice's selection", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    bob.player.start();
    eventually("alice plays with bob", || !alice.player.state().paused).await;
    eventually("carol plays with bob", || !carol.player.state().paused).await;
    carol.player.pause();
    eventually("bob pauses with carol", || bob.player.state().paused).await;
}

/// A browser streams the file of a desktop that hosts, and one of a
/// desktop that joined, which it meets over the host's relay.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_streams_a_desktops_file() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net
        .home()
        .desktop_with_files("alice", ep1.files())
        .await
        .hosting()
        .await;
    let bob = net.home().browser("bob", vec![]).await;
    let carol = net.home().desktop_with_files("carol", ep1.files()).await;
    all_see(&[&alice, &bob, &carol], &["alice", "bob", "carol"]).await;

    select(&alice, &["ep1"], "ep1");
    eventually("carol has the video selected", || {
        carol.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    ep1.stream(&carol, &bob).await;
}

/// A desktop streams the file a browser shares, both clients of a room.
#[tokio::test(flavor = "multi_thread")]
async fn a_desktop_streams_a_browsers_file() {
    let ep1 = Episode::on_disk();
    let net = Net::loopback().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bob = net.home().browser("bob", ep1.files()).await;
    let carol = net.home().desktop("carol", &[]).await;
    all_see(&[&alice, &bob, &carol], &["alice", "bob", "carol"]).await;

    select(&alice, &["ep1"], "ep1");
    eventually("bob has the video selected", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    ep1.stream(&bob, &carol).await;
}

/// A host that speaks no WebRTC cannot be reached from a browser, which
/// says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_is_told_that_an_older_host_needs_a_newer_niketsu() {
    let net = Net::loopback().await;
    let _alice = net.home().older_host().await;
    let bob = net.home().browser("bob", vec![]).await;
    eventually("bob is told", || {
        let told = bob.ui.state().messages;
        told.iter()
            .any(|m| m == "The host needs a newer version of niketsu.")
    })
    .await;
}

/// A browser that fails to meet its host over WebRTC is told so once the
/// dial fails, not once the circuit to the host idles out.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_is_told_at_once_that_it_cannot_reach_the_host() {
    let net = Net::loopback().await;
    let alice = net.home().misleading_host().await;
    let bob = net.home().browser("bob", vec![]).await;
    eventually("bob offers", || alice.offers() == 1).await;
    within(CLOSED_AT_ONCE, "bob is told", || told(&bob, UNREACHABLE)).await;
}
