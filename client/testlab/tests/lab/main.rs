//! The scenarios that need a network of routers: peers in homes behind
//! NATs, over links that are slow or lose packets, in Linux network
//! namespaces with the kernel's NAT (`Net::lab`). No root: the binary
//! enters a user namespace as it starts. `client/testlab/lab.sh` runs them,
//! one at a time; the default profile of nextest leaves them out.

#![cfg(target_os = "linux")]

use niketsu_testlab::{Joiner, Link, Nat, Net, all_see, two_peers_meet_in_a_room};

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
    two_peers_meet_in_a_room(&net, Joiner::Desktop).await;
}

/// The bug loopback hid (`57260c0`): the desktop that answers sent no
/// check until one arrived, and its NAT lets none in before it sent one.
#[tokio::test]
async fn a_browser_joins_a_desktops_room_across_two_home_nats() {
    let net = Net::lab().await;
    two_peers_meet_in_a_room(&net, Joiner::Browser).await;
}

#[tokio::test]
async fn a_browser_joins_over_a_slow_link_that_loses_packets() {
    let net = Net::lab().await;
    let alice = net.home().desktop("alice", &[]).await.hosting().await;
    let bobs = net.home().over(Link::phone_on_a_train());
    let bob = bobs.browser("bob", vec![]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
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
