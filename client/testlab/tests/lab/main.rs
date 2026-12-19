//! The scenarios that need a network of routers: peers in homes behind
//! NATs, over links that are slow or lose packets, in Linux network
//! namespaces with the kernel's NAT (`Net::lab`). No root: the binary
//! enters a user namespace as it starts. `client/testlab/lab.sh` runs them,
//! one at a time; the default profile of nextest leaves them out.

#![cfg(target_os = "linux")]

use std::time::Duration;

use niketsu_testlab::{
    Joiner, Link, Nat, Net, UNREACHABLE, all_see, playback_control_reaches_the_other_peer,
    two_peers_meet_in_a_room, within,
};

/// A client gives up on a direct connection to its host after 30 s (the
/// communicator's `DIRECT_CONNECT_TIMEOUT`) and tells its user half a
/// second later, as its next attempt begins.
const PUNCH_GIVEN_UP: Duration = Duration::from_secs(40);

/// Before the test runner starts its threads: a user namespace is entered
/// by a process of one thread only.
#[ctor::ctor(unsafe)]
fn before_any_thread() {
    niketsu_testlab::enter_user_namespace();
}

/// The lab is a NAT at all: homes behind a home's router reach the relay
/// and neither reaches into the other, so what joins them later got through
/// their NATs by itself. A home in the open is reached.
#[tokio::test]
async fn homes_reach_the_relay_and_not_each_other() {
    let net = Net::lab().await;
    let (alices, bobs) = (net.home().behind(Nat::Home), net.home().behind(Nat::Home));
    for (from, to) in [(&alices, &bobs), (&bobs, &alices)] {
        assert!(from.reaches_the_relay().await, "a home reaches the relay");
        assert!(
            !from.reaches(to).await,
            "a home is reached at its own address"
        );
        assert!(
            !from.reaches_the_router_of(to).await,
            "a home is reached at its router's address"
        );
    }
    let open = net.home().behind(Nat::Open);
    assert!(alices.reaches(&open).await, "a home in the open is reached");
}

#[tokio::test]
async fn a_desktop_joins_a_desktops_room_across_two_home_nats() {
    let net = Net::lab().await;
    two_peers_meet_in_a_room(&net.home(), &net.home(), Joiner::Desktop).await;
}

/// Two NATs in a row before each of them, as a flat's router behind the
/// building's or a phone carrier's: each peer is seen from outside at the
/// outer router's address, at one port, and a hole punched there goes
/// through both. Takes about 2 s.
#[tokio::test]
async fn a_desktop_joins_a_desktops_room_across_two_nats_in_a_row_on_each_side() {
    let net = Net::lab().await;
    let (alices_building, bobs_building) = (net.home(), net.home());
    let alices = net.home().within(&alices_building);
    let bobs = net.home().within(&bobs_building);
    for (home, building) in [(&alices, &alices_building), (&bobs, &bobs_building)] {
        assert!(
            home.is_seen_at_the_router_of(building).await,
            "a home within another is seen at the outer router's address"
        );
        assert!(
            home.is_seen_at_one_port().await,
            "two home routers in a row give one port for every destination"
        );
    }
    two_peers_meet_in_a_room(&alices, &bobs, Joiner::Desktop).await;
}

/// The bug loopback hid (`57260c0`): the desktop that answers sent no
/// check until one arrived, and its NAT lets none in before it sent one.
#[tokio::test]
async fn a_browser_joins_a_desktops_room_across_two_home_nats() {
    let net = Net::lab().await;
    two_peers_meet_in_a_room(&net.home(), &net.home(), Joiner::Browser).await;
}

#[tokio::test]
async fn a_browser_joins_over_a_slow_link_that_loses_packets() {
    let net = Net::lab().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bobs = net.home().over(Link::phone_on_a_train());
    let bob = bobs.browser("bob", vec![]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
}

/// Behind a symmetric NAT, as a company's or a phone carrier's, each
/// destination sees another port, so a hole punched to where the relay saw
/// bob leads nowhere, and his punch to alice comes from a port her router
/// was not sent to. Bob never gets a direct connection to alice, the host:
/// once the punch's time is up he is told so and is in no room, and alice
/// never sees him. Takes 32 s.
#[tokio::test]
async fn a_peer_behind_a_symmetric_nat_is_told_that_no_direct_connection_came_about() {
    let net = Net::lab().await;
    let (alices, bobs) = (net.home(), net.home().behind(Nat::Symmetric));
    assert!(
        alices.is_seen_at_one_port().await,
        "a home's router gives one port for every destination"
    );
    assert!(
        !bobs.is_seen_at_one_port().await,
        "a symmetric NAT gives one port for every destination"
    );
    let alice = alices.desktop("alice", &[]).await.hosting().await;
    let bob = bobs.desktop("bob", &[]).await;
    within(
        PUNCH_GIVEN_UP,
        "bob is told that no direct connection came about",
        || bob.ui.state().told(UNREACHABLE),
    )
    .await;
    assert_eq!(bob.ui.state().hosts(), None, "bob is shown a room");
    assert_eq!(alice.ui.state().user_names(), ["alice"]);
}

/// A room is joined and kept in step from a home whose line loses one
/// packet in twenty and varies its delay, as a busy café's Wi-Fi does:
/// QUIC sends again what was lost. Takes about 3 s.
#[tokio::test]
async fn a_room_is_joined_and_kept_in_step_over_a_line_that_loses_5_percent_and_jitters() {
    let net = Net::lab().await;
    let wifi = Link {
        delay: Duration::from_millis(20),
        jitter: Duration::from_millis(15),
        loss: 5.0,
        rate: None,
    };
    playback_control_reaches_the_other_peer(&net.home(), &net.home().over(wifi)).await;
}

/// The same over a line that loses one packet in five, either way. Takes
/// about 5 s, some seconds more where a handshake loses its packets twice
/// and waits to send them again.
#[tokio::test]
async fn a_room_is_joined_and_kept_in_step_over_a_line_that_loses_20_percent() {
    let net = Net::lab().await;
    let bad = Link {
        loss: 20.0,
        ..Link::default()
    };
    playback_control_reaches_the_other_peer(&net.home(), &net.home().over(bad)).await;
}

/// The same through a relay 150 ms away each way, as one on another
/// continent, while the peers are near each other: the relay only
/// introduces them. Takes about 4 s.
#[tokio::test]
async fn a_room_is_joined_and_kept_in_step_through_a_far_relay() {
    let far = Link {
        delay: Duration::from_millis(150),
        ..Link::default()
    };
    let net = Net::lab_with_the_relay_over(far).await;
    playback_control_reaches_the_other_peer(&net.home(), &net.home()).await;
}

/// What discovery in a local network needs of the lab: two devices of one
/// home hear each other's multicast, as mDNS sends it.
#[tokio::test]
async fn multicast_crosses_a_home() {
    let net = Net::lab().await;
    assert!(
        net.home().hears_its_own_multicast().await,
        "multicast did not cross the home"
    );
}
