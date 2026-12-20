//! Two peers in one process over loopback, each with a swarm of its own.

use std::time::Duration;

use futures::{AsyncReadExt, AsyncWriteExt};
use niketsu_webrtc::Config;
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout};

use crate::harness::{self, Link, PATIENCE, Peer, Seen, Shape, bytes, connect, open, serve};

const TEN_MB: usize = 10_000_000;

/// What `niketsu_core` reads of a video at a time.
const CHUNK: usize = 512_000;

#[tokio::test]
async fn ten_megabytes_arrive_whole_both_ways() {
    let (mut a, mut b) = (Peer::new(), Peer::new());
    connect(&mut a, &mut b).await;
    serve(&b, "/back", |mut s| async move {
        let mut got = Vec::new();
        s.read_to_end(&mut got).await.unwrap();
        s.write_all(&got).await.unwrap();
        s.close().await.unwrap();
    });

    let sent = bytes(1, TEN_MB);
    let mut stream = open(&a, b.id, "/back").await;
    stream.write_all(&sent).await.unwrap();
    stream.close().await.unwrap();
    let mut back = Vec::new();
    stream.read_to_end(&mut back).await.unwrap();
    assert!(back == sent, "{} bytes came back", back.len());
}

/// Offer and answer go as their fields, as peers send them through whoever
/// introduces them, and a connection opens on what they are written into,
/// also beside an address seen by STUN that leads nowhere.
#[tokio::test]
async fn a_connection_opens_on_descriptions_sent_as_their_fields() {
    use niketsu_protocol::punch::{Candidate, CandidateKind};

    let (mut a, mut b) = (Peer::new(), Peer::new());
    let (mut offer, pending) = a.control.offer_description().await.unwrap();
    offer.candidates.push(Candidate {
        host: "192.0.2.1".into(),
        port: 9,
        priority: 1,
        kind: CandidateKind::ServerReflexive,
    });
    let answer = b.control.answer_description(&offer).await.unwrap();
    let addr = pending.accept_description(&answer).await.unwrap();
    a.dial(addr.with(libp2p::multiaddr::Protocol::P2p(b.id)));
    a.connected().await;
    b.connected().await;
}

#[tokio::test]
async fn the_other_end_sees_one_end_go() {
    for gone_is_offerer in [true, false] {
        let (mut a, mut b) = (Peer::new(), Peer::new());
        connect(&mut a, &mut b).await;
        let (gone, mut left) = match gone_is_offerer {
            true => (a, b),
            false => (b, a),
        };
        let start = Instant::now();
        drop(gone);
        assert!(matches!(left.next().await, Seen::Closed(..)));
        // well before any timeout of ICE or the swarm
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
    }
}

#[tokio::test]
async fn a_description_that_is_not_ours_is_an_error() {
    let (a, b) = (Peer::new(), Peer::new());
    let (offer, pending) = a.control.offer().await.unwrap();
    let candidates = "a=candidate:1 1 udp 1 10.0.0.1 9 typ host\r\n".repeat(300);
    let refused = [
        String::new(),
        "nonsense".into(),
        offer.replace("a=fingerprint", "a=nothing"),
        offer.replace("v=0", "v=nonsense"),
        offer.clone() + &candidates,
        offer.clone() + &"a=x\r\n".repeat(100_000),
    ];
    for sdp in &refused {
        assert!(b.control.answer(sdp).await.is_err(), "{sdp}");
    }
    let answer = b.control.answer(&offer).await.unwrap();
    let (_, other) = a.control.offer().await.unwrap();
    assert!(other.accept(&(answer.clone() + &candidates)).await.is_err());
    assert!(pending.accept(&answer.replace("v=0", "")).await.is_err());
}

#[tokio::test]
async fn an_attempt_nobody_answers_ends_in_time_and_frees_its_sockets() {
    // shorter than the 10 s niketsu waits, so that the test is quick
    let open_timeout = Duration::from_secs(1);
    let config = Config {
        open_timeout,
        ..Config::default()
    };
    let (a, mut b) = (Peer::new(), Peer::with(config));
    // an offer whose maker never takes the answer
    let (offer, pending) = a.control.offer().await.unwrap();
    let start = Instant::now();
    let answer = b.control.answer(&offer).await.unwrap();
    match b.next().await {
        Seen::IncomingFailed(why) => assert!(why.contains("Timeout"), "{why}"),
        other => panic!("not failed: {other:?}"),
    }
    let took = start.elapsed();
    assert!(
        took >= open_timeout && took < open_timeout + Duration::from_secs(2),
        "{took:?}"
    );
    let port = harness::loopback_candidate(&answer);
    UdpSocket::bind(port).await.expect("the socket is closed");
    drop(pending);
}

/// The viewer `a` reads `n` chunks of the provider `b` through a link of
/// `shape`, one after the other as niketsu's reader does, and pings it
/// meanwhile on another stream: how long they took, and the longest ping.
async fn chunks(shape: Shape, n: usize) -> (Duration, Duration) {
    let (mut a, mut b) = (Peer::new(), Peer::new());
    let mut link = Link::bind().await;
    let (offer, pending) = a.control.offer().await.unwrap();
    let answer = b
        .control
        .answer(&harness::only_candidate(&offer, link.for_a))
        .await
        .unwrap();
    let (at_a, at_b) = (
        harness::loopback_candidate(&offer),
        harness::loopback_candidate(&answer),
    );
    link.start(at_a, at_b, shape);
    let addr = pending
        .accept(&harness::only_candidate(&answer, link.for_b))
        .await
        .unwrap();
    a.dial(addr);
    a.connected().await;
    b.connected().await;

    serve(&b, "/chunk", |mut s| async move {
        let chunk = bytes(2, CHUNK);
        let mut ask = [0];
        while s.read_exact(&mut ask).await.is_ok() {
            s.write_all(&chunk).await.unwrap();
        }
    });
    serve(&b, "/ping", |mut s| async move {
        let mut ping = [0];
        while s.read_exact(&mut ping).await.is_ok() {
            s.write_all(&ping).await.unwrap();
        }
    });
    let mut chunks = open(&a, b.id, "/chunk").await;
    let mut ping = open(&a, b.id, "/ping").await;
    let (stop, mut stopped) = tokio::sync::oneshot::channel::<()>();
    let pinging = tokio::spawn(async move {
        let mut worst = Duration::ZERO;
        loop {
            let start = Instant::now();
            ping.write_all(b"p").await.unwrap();
            let mut pong = [0];
            ping.read_exact(&mut pong).await.unwrap();
            worst = worst.max(start.elapsed());
            tokio::select! {
                _ = &mut stopped => return worst,
                () = tokio::time::sleep(Duration::from_millis(50)) => {}
            }
        }
    });

    let start = Instant::now();
    let mut chunk = vec![0; CHUNK];
    for _ in 0..n {
        chunks.write_all(&[1]).await.unwrap();
        timeout(PATIENCE, chunks.read_exact(&mut chunk))
            .await
            .unwrap()
            .unwrap();
    }
    let took = start.elapsed();
    stop.send(()).unwrap();
    let worst = pinging.await.unwrap();
    eprintln!("{n} chunks in {took:?}, worst ping {worst:?}");
    (took, worst)
}

#[tokio::test]
async fn pings_stay_quick_while_chunks_cross_a_slow_link() {
    let shape = Shape {
        bits_per_s: 4e6,
        delay: Duration::from_millis(20),
        queue: Duration::from_millis(200),
    };
    let (took, worst) = chunks(shape, 3).await;
    // the chunks alone take 3 s on this link
    assert!(took > Duration::from_secs(3), "{took:?}");
    // about 0.55 s; 1.7 s when as much as 1 MiB may be unsent
    assert!(worst < Duration::from_secs(1), "{worst:?}");
}

/// Far away, what may be unsent grows to fill the link: 64 KiB a round
/// trip of 100 ms are 5.2 Mbit/s at most.
#[tokio::test]
async fn chunks_cross_a_far_link_at_its_pace() {
    let shape = Shape {
        bits_per_s: 50e6,
        delay: Duration::from_millis(50),
        queue: Duration::from_millis(200),
    };
    let n = 10;
    let (took, _) = chunks(shape, n).await;
    // about 15 Mbit/s
    let mbit = (n * CHUNK * 8) as f64 / took.as_secs_f64() / 1e6;
    assert!(mbit > 7.0, "{mbit:.1} Mbit/s");
}
