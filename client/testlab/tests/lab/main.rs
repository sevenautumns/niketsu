//! The scenarios that need a network of routers: peers in homes behind
//! NATs, over links that are slow or lose packets, in Linux network
//! namespaces with the kernel's NAT (`Net::lab`). No root: the binary
//! enters a user namespace as it starts. `client/testlab/lab.sh` runs them,
//! one at a time; the default profile of nextest leaves them out, and so
//! does the coverage (tarpaulin's `--cfg tarpaulin`), which runs without
//! the lab's machine.

#![cfg(all(target_os = "linux", not(tarpaulin)))]

use std::time::Duration;

use niketsu_core::playlist::Video;
use niketsu_testlab::{
    Episode, HOST_LOST, Home, Joiner, Link, Nat, Net, RELAY_LOST, UNREACHABLE, all_see, eventually,
    playback_control_reaches_the_other_peer, select, two_peers_meet_in_a_room, within,
};

/// A guest gives up on a direct connection to its host 20 s after it asked
/// the relay to meet it (the communicator's `DIRECT_CONNECT_TIMEOUT`), and
/// its user is told so; with the time it takes to join, at most this.
const PUNCH_GIVEN_UP: Duration = Duration::from_secs(30);

/// What the relay tells at once, well before a guest would give up.
const TOLD_AT_ONCE: Duration = Duration::from_secs(10);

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

/// The lab leaves a home its way out whatever is made after it: the home
/// made first reaches the relay with a dozen more homes there, and the
/// first device of each with a second beside it. The bridges of the lab
/// keep their addresses for that; left to the kernel, each new router or
/// device may change the address the ones before it send to, and this
/// fails all but one time in a thousand.
#[tokio::test]
async fn what_is_made_later_leaves_a_home_its_way_to_the_relay() {
    let net = Net::lab().await;
    let first = net.home();
    assert!(first.reaches_the_relay().await, "a home reaches the relay");
    for _ in 0..12 {
        let home = net.home();
        assert!(home.reaches_the_relay().await, "a home reaches the relay");
        assert!(
            home.hears_its_own_multicast().await,
            "a home's second device hears its first"
        );
        assert!(
            home.reaches_the_relay().await,
            "a second device cut the home's first off"
        );
    }
    assert!(
        first.reaches_the_relay().await,
        "the homes made later cut the first off"
    );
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
/// once he has waited 20 s for one he is told so and is in no room, and
/// alice never sees him. Takes 21 s.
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

/// A client's line goes silent, as when its home's internet drops, and
/// comes back. Alice, the host, sees bob leave once her pings to him go
/// unanswered, and bob is told the room is lost; with his line back he is
/// in the room again by himself, where alice went meanwhile. Takes about
/// 7 s: the pings give up after 3 s.
#[tokio::test]
async fn a_client_whose_line_went_silent_is_back_in_the_room_once_it_returns() {
    let net = Net::lab().await;
    let alice = net.home().desktop("alice", &["ep1"]).await.hosting().await;
    let bobs = net.home();
    let bob = bobs.desktop("bob", &["ep1"]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    select(&alice, &["ep1"], "ep1");
    eventually("bob loads alice's selection", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;

    bobs.cut().await;
    eventually("alice sees bob leave", || {
        alice.ui.state().user_names() == ["alice"]
    })
    .await;
    eventually("bob is told the room is lost", || {
        bob.ui.state().told(HOST_LOST)
    })
    .await;
    assert_eq!(bob.ui.state().hosts(), None, "bob is shown a room");
    alice.player.seek(Duration::from_secs(600));

    bobs.mend().await;
    eventually("bob is back in the room", || {
        bob.ui.state().hosts() == Some(false)
    })
    .await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    eventually("bob is where alice went meanwhile", || {
        bob.player.state().position == Duration::from_secs(600)
    })
    .await;
}

/// The host's line goes silent. Bob is told the room is lost and, as the
/// relay forgets a host it no longer hears, hosts the room himself with
/// the video where it was; alice is told she lost the relay. With her line
/// back she joins bob's room by herself and is where bob went meanwhile.
/// Takes about 10 s.
#[tokio::test]
async fn a_client_hosts_when_the_hosts_line_goes_silent_and_the_host_joins_it_back() {
    let net = Net::lab().await;
    let alices = net.home();
    let alice = alices.desktop("alice", &["ep1"]).await.hosting().await;
    let bob = net.home().desktop("bob", &["ep1"]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    select(&alice, &["ep1"], "ep1");
    // a seek before her player holds the video is a seek in nothing
    eventually("alice has the video loaded", || {
        alice.player.state().video == Some(Video::from("ep1"))
    })
    .await;
    alice.player.seek(Duration::from_secs(600));
    eventually("bob is where alice is", || {
        let player = bob.player.state();
        player.video == Some(Video::from("ep1")) && player.position == Duration::from_secs(600)
    })
    .await;

    alices.cut().await;
    eventually("bob is told the room is lost", || {
        bob.ui.state().told(HOST_LOST)
    })
    .await;
    eventually("bob hosts the room", || {
        bob.ui.state().hosts() == Some(true)
    })
    .await;
    eventually("alice is told she lost the relay", || {
        alice.ui.state().told(RELAY_LOST)
    })
    .await;
    let player = bob.player.state();
    assert_eq!(player.video, Some(Video::from("ep1")), "bob plays on");
    assert_eq!(player.position, Duration::from_secs(600), "bob plays on");
    bob.player.seek(Duration::from_secs(900));

    alices.mend().await;
    eventually("alice joins bob's room", || {
        alice.ui.state().hosts() == Some(false)
    })
    .await;
    for peer in [&alice, &bob] {
        eventually(&format!("{} sees bob host them both", peer.name()), || {
            let shown = peer.ui.state();
            shown.user_names() == ["alice", "bob"] && shown.host_names() == ["bob"]
        })
        .await;
    }
    eventually("alice is where bob went meanwhile", || {
        alice.player.state().position == Duration::from_secs(900)
    })
    .await;
}

/// A client's laptop is carried to another home: it gets an address
/// behind another router, and what it had open leads nowhere, as QUIC here
/// does not follow a peer to a new address. Bob is told the room is lost
/// and is back in it by himself, from where he is now, and follows it
/// again. Takes about 6 s: the pings give up after 3 s.
#[tokio::test]
async fn a_client_carried_to_another_home_is_back_in_the_room_by_itself() {
    let net = Net::lab().await;
    let alice = net.home().desktop("alice", &["ep1"]).await.hosting().await;
    let (bobs, friends) = (net.home(), net.home());
    let bob = bobs.desktop("bob", &["ep1"]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    select(&alice, &["ep1"], "ep1");
    eventually("bob loads alice's selection", || {
        bob.player.state().video == Some(Video::from("ep1"))
    })
    .await;

    bobs.moves_to(&friends).await;
    assert!(
        bobs.is_seen_at_the_router_of(&friends).await,
        "a device that moved is seen at its new router's address"
    );
    eventually("bob is told the room is lost", || {
        bob.ui.state().told(HOST_LOST)
    })
    .await;
    eventually("bob is back in the room", || {
        bob.ui.state().hosts() == Some(false)
    })
    .await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    alice.player.seek(Duration::from_secs(600));
    eventually("bob follows alice's seek", || {
        bob.player.state().position == Duration::from_secs(600)
    })
    .await;
}

/// Two desktops in one home, each looking for others nearby by mDNS, as
/// desktops do: they meet. Takes about 2 s.
#[tokio::test]
async fn two_desktops_with_mdns_meet_in_one_home() {
    let net = Net::lab().await;
    let home = net.home().with_mdns();
    two_peers_meet_in_a_room(&home, &home, Joiner::Desktop).await;
}

/// In one home a client that looks for others by mDNS meets a host that
/// does not: mDNS finds nobody, and the router does not turn a punch to
/// its own address back in, but the client dials the host where the host
/// listens in the home, which the relay passed on to it, as both are seen
/// at one address. Takes about 2 s.
#[tokio::test]
async fn a_client_with_mdns_meets_a_host_without_it_where_the_host_listens() {
    let net = Net::lab().await;
    let home = net.home();
    assert!(
        !home.hairpins().await,
        "a home's router turns back in what its devices send to its own address"
    );
    two_peers_meet_in_a_room(&home, &home.clone().with_mdns(), Joiner::Desktop).await;
}

/// Two desktops in one home without mDNS, as on an iPhone that may not
/// look for others nearby: the client then does not dial where the host
/// listens in the home, though the relay passed it on, and a punch to the
/// router's address does not turn back in. Bob never gets a direct
/// connection to alice and is told so once he has waited 20 s for one.
/// Takes 21 s.
#[tokio::test]
async fn two_desktops_without_mdns_in_one_home_are_told_that_no_direct_connection_came_about() {
    let net = Net::lab().await;
    let home = net.home();
    assert!(
        !home.hairpins().await,
        "a home's router turns back in what its devices send to its own address"
    );
    let alice = home.desktop("alice", &[]).await.hosting().await;
    let bob = home.desktop("bob", &[]).await;
    within(
        PUNCH_GIVEN_UP,
        "bob is told that no direct connection came about",
        || bob.ui.state().told(UNREACHABLE),
    )
    .await;
    assert_eq!(bob.ui.state().hosts(), None, "bob is shown a room");
    assert_eq!(alice.ui.state().user_names(), ["alice"]);
}

/// Bob, who has not the video, plays it from alice over a line of 4 Mbit/s
/// and 40 ms each way that loses one packet in a hundred, as a slow DSL:
/// what his player reads is alice's file byte for byte. Meanwhile the
/// room's own messages get through beside the chunks: alice's seek reaches
/// him, and nobody is told the room is lost. Takes about 8 s, most of it
/// the 1.3 MB through the line, which the losses slow below its rate.
#[tokio::test]
async fn a_video_streams_byte_for_byte_over_a_slow_line_and_the_room_keeps_in_step() {
    let ep1 = Episode::on_disk();
    let net = Net::lab().await;
    let slow = Link {
        delay: Duration::from_millis(40),
        jitter: Duration::ZERO,
        loss: 1.0,
        rate: Some(4_000),
    };
    let alice = net
        .home()
        .desktop_with_files("alice", ep1.files())
        .await
        .hosting()
        .await;
    let bob = net.home().over(slow).desktop("bob", &[]).await;
    all_see(&[&alice, &bob], &["alice", "bob"]).await;
    select(&alice, &["ep1"], "ep1");
    alice.ui.act(niketsu_core::ui::FileShareChange {});
    ep1.request(&alice, &bob).await;

    let (received, ()) = tokio::join!(bob.read_stream(), async {
        alice.player.seek(Duration::from_secs(600));
        eventually("bob follows alice's seek while the video streams", || {
            bob.player.state().position == Duration::from_secs(600)
        })
        .await;
    });
    let received = received.expect("bob's player reads the stream to its end");
    assert_eq!(received.len(), ep1.content.len());
    assert!(received == ep1.content, "the stream differs from the file");
    assert!(!bob.ui.state().told(HOST_LOST), "bob lost the room");
    assert_eq!(alice.ui.state().user_names(), ["alice", "bob"]);
}

/// The lab has routers between two homes, as the internet has, where a
/// home says so: a packet with a TTL of 4, as the first that open a NAT
/// for a guest, dies on the way to the other home's router, and one that
/// goes all the way arrives. Without them the first arrive.
#[tokio::test]
async fn a_packet_with_a_short_ttl_dies_on_the_way_to_a_home_some_routers_away() {
    let net = Net::lab().await;
    let (alices, bobs) = (net.home().hops(2), net.home().hops(2));
    for (from, to) in [(&alices, &bobs), (&bobs, &alices)] {
        assert!(from.reaches_the_relay().await, "a home reaches the relay");
        assert!(
            !to.is_reached_by_a_packet_from(from, 4).await,
            "a packet with a TTL of 4 crossed five routers"
        );
        assert!(
            to.is_reached_by_a_packet_from(from, 64).await,
            "a packet that goes all the way did not arrive"
        );
    }
    let (near, nearby) = (net.home(), net.home());
    assert!(
        nearby.is_reached_by_a_packet_from(&near, 4).await,
        "a packet with a TTL of 4 died between two routers at the internet"
    );
}

/// The lab has a router that remembers a packet that came to it unasked,
/// as some routers do: what its device sends afterwards to where that came
/// from leaves from another port. A home's router as most are does not.
#[tokio::test]
async fn a_router_that_remembers_an_early_packet_gives_its_device_another_port() {
    let net = Net::lab().await;
    let remembering = net.home().behind(Nat::Remembering);
    assert!(
        remembering.reaches_the_relay().await,
        "a home reaches the relay"
    );
    assert!(
        remembering.is_seen_at_one_port().await,
        "a router that remembers gives one port for every destination"
    );
    assert!(
        remembering.remembers_an_early_packet().await,
        "the router forgot the early packet"
    );
    assert!(
        !net.home().remembers_an_early_packet().await,
        "a home's router remembered an early packet"
    );
}

/// What a guest behind a router that remembers relies on: its home and its
/// host's stand some routers away from each other, and its router
/// remembers an early packet.
async fn far_apart_and_remembering(hosts: &Home, guests: &Home, remembering: &Home) {
    for home in [hosts, guests] {
        assert!(home.reaches_the_relay().await, "a home reaches the relay");
    }
    assert!(
        !remembering.is_reached_by_a_packet_from(hosts, 4).await,
        "a packet with a TTL of 4 reached the router that remembers"
    );
    assert!(
        remembering.remembers_an_early_packet().await,
        "the router forgot the early packet"
    );
}

/// Bob, the guest, stands behind a router that remembers what comes to it
/// unasked (G18), some routers from alice: had what opens alice's NAT for
/// him reached his router before he dialed her, he would dial her from a
/// port her NAT was not opened for. The first of it dies on the way, and
/// they meet. Takes about 2 s.
#[tokio::test]
async fn a_desktop_joins_from_behind_a_router_that_remembers_early_packets() {
    let net = Net::lab().await;
    let alices = net.home().hops(2);
    let bobs = net.home().behind(Nat::Remembering).hops(2);
    far_apart_and_remembering(&alices, &bobs, &bobs).await;
    two_peers_meet_in_a_room(&alices, &bobs, Joiner::Desktop).await;
}

/// The same over a line that loses one packet in twenty and varies its
/// delay, so that a dial may be lost and come again after what opens
/// alice's NAT went further. Takes about 3 s, some seconds more where a
/// dial is lost.
#[tokio::test]
async fn a_desktop_joins_from_behind_a_router_that_remembers_over_a_line_that_loses_and_jitters() {
    let net = Net::lab().await;
    let wifi = Link {
        delay: Duration::from_millis(20),
        jitter: Duration::from_millis(15),
        loss: 5.0,
        rate: None,
    };
    let alices = net.home().hops(2);
    let bobs = net.home().behind(Nat::Remembering).hops(2).over(wifi);
    far_apart_and_remembering(&alices, &bobs, &bobs).await;
    two_peers_meet_in_a_room(&alices, &bobs, Joiner::Desktop).await;
}

/// The same where the router that remembers is the building's, which bob's
/// flat's router stands behind: two NATs in a row on his side. What opens
/// alice's NAT dies before it reaches the outer one. Takes about 2 s.
#[tokio::test]
async fn a_desktop_joins_from_behind_two_nats_in_a_row_the_outer_of_which_remembers() {
    let net = Net::lab().await;
    let alices = net.home().hops(2);
    let building = net.home().behind(Nat::Remembering).hops(2);
    let bobs = net.home().within(&building);
    far_apart_and_remembering(&alices, &bobs, &building).await;
    assert!(
        bobs.is_seen_at_the_router_of(&building).await,
        "a home within another is seen at the outer router's address"
    );
    two_peers_meet_in_a_room(&alices, &bobs, Joiner::Desktop).await;
}

/// Two homes on IPv6 alone, each behind a router that lets in only what
/// answers what went out: they reach the relay on IPv6, neither reaches
/// the other unasked, and they meet. Takes about 2 s.
#[tokio::test]
async fn a_desktop_joins_a_desktops_room_across_two_ipv6_routers() {
    let net = Net::lab_with_ipv6().await;
    let (alices, bobs) = (net.home().on_ipv6(), net.home().on_ipv6());
    for (from, to) in [(&alices, &bobs), (&bobs, &alices)] {
        assert!(!from.has_ipv4().await, "a home on IPv6 alone has IPv4");
        assert!(from.reaches_the_relay().await, "a home reaches the relay");
        assert!(
            !from.reaches(to).await,
            "a home on IPv6 is reached at its own address unasked"
        );
    }
    two_peers_meet_in_a_room(&alices, &bobs, Joiner::Desktop).await;
}

/// Bob is on IPv6 alone, alice, the host, on IPv4 alone: the relay sees
/// them in no family in common, and bob is told at once that he cannot
/// reach her, and is in no room.
#[tokio::test]
async fn a_guest_on_ipv6_alone_is_told_at_once_that_it_cannot_reach_a_host_on_ipv4() {
    let net = Net::lab_with_ipv6().await;
    let (alices, bobs) = (net.home(), net.home().on_ipv6());
    assert!(alices.reaches_the_relay().await, "a home reaches the relay");
    assert!(bobs.reaches_the_relay().await, "a home reaches the relay");
    assert!(!bobs.has_ipv4().await, "a home on IPv6 alone has IPv4");
    let alice = alices.desktop("alice", &[]).await.hosting().await;
    let bob = bobs.desktop("bob", &[]).await;
    within(
        TOLD_AT_ONCE,
        "bob is told that he cannot reach alice",
        || bob.ui.state().told(UNREACHABLE),
    )
    .await;
    assert_eq!(bob.ui.state().hosts(), None, "bob is shown a room");
    assert_eq!(alice.ui.state().user_names(), ["alice"]);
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
