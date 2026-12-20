//! Where a peer behind a NAT is seen from outside, asked of a STUN server.

use std::net::SocketAddr;
use std::time::Duration;

use niketsu_webrtc::{Config, StunServer};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::harness::{self, Peer, connect};

/// Where the server says a peer is seen: an address no one has.
const SEEN: &str = "192.0.2.7:4242";

/// A binding success that names `SEEN`, as RFC 8489 has it.
fn reply(id: &[u8]) -> Vec<u8> {
    let cookie = [0x21, 0x12, 0xa4, 0x42];
    let SocketAddr::V4(seen) = SEEN.parse().unwrap() else {
        unreachable!()
    };
    let port = seen.port() ^ 0x2112;
    let ip = seen
        .ip()
        .octets()
        .into_iter()
        .zip(cookie)
        .map(|(o, c)| o ^ c);
    let mut out = vec![0x01, 0x01, 0, 12];
    out.extend(cookie);
    out.extend(id);
    out.extend([0, 0x20, 0, 8, 0, 1]);
    out.extend(port.to_be_bytes());
    out.extend(ip);
    out
}

/// A STUN server on loopback that answers with `SEEN`, or not at all, and
/// tells whom it was asked by.
async fn server(answers: bool) -> (StunServer, mpsc::UnboundedReceiver<SocketAddr>) {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let (asked, by) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut buf = vec![0; 2048];
        loop {
            let (n, from) = socket.recv_from(&mut buf).await.unwrap();
            // a binding request, without attributes
            assert_eq!((n, &buf[..2]), (20, &[0, 1][..]));
            _ = asked.send(from);
            if answers {
                socket.send_to(&reply(&buf[8..20]), from).await.unwrap();
            }
        }
    });
    let server = StunServer {
        name: "localhost".into(),
        port,
    };
    (server, by)
}

fn config(stun: StunServer) -> Config {
    Config {
        stun: Some(stun),
        ..Config::default()
    }
}

/// The address of each reflexive candidate. str0m names no base.
fn reflexive(sdp: &str) -> Vec<String> {
    sdp.lines()
        .filter(|l| l.starts_with("a=candidate:") && l.contains(" typ srflx"))
        .map(|l| {
            let fields: Vec<&str> = l.split_whitespace().collect();
            format!("{}:{}", fields[4], fields[5])
        })
        .collect()
}

#[tokio::test]
async fn a_description_names_where_the_server_sees_the_socket_it_asked_from() {
    let (stun, mut asked) = server(true).await;
    let a = Peer::with(config(stun));
    let (offer, _pending) = a.control.offer().await.unwrap();
    let from = asked.recv().await.unwrap();
    let host = harness::loopback_candidate(&offer);
    assert_eq!(from, host, "asked from the socket of the connection");
    assert_eq!(reflexive(&offer), [SEEN]);
}

/// A peer learns of its STUN server after its transport is made: from
/// the relay, once it is let in.
#[tokio::test]
async fn a_server_told_later_is_asked_from_then_on() {
    let (stun, _asked) = server(true).await;
    let mut a = Peer::with(Config::default());
    let (offer, _pending) = a.control.offer().await.unwrap();
    assert!(reflexive(&offer).is_empty());
    a.control.set_stun(Some(stun));
    let (offer, _pending) = a.control.offer().await.unwrap();
    assert_eq!(reflexive(&offer), [SEEN]);
}

#[tokio::test]
async fn a_server_that_does_not_answer_holds_up_a_description_briefly() {
    let (stun, _asked) = server(false).await;
    let unknown = StunServer {
        name: "nothing.invalid".into(),
        port: 3478,
    };
    for stun in [stun, unknown] {
        let a = Peer::with(config(stun));
        let start = Instant::now();
        let (offer, _pending) = a.control.offer().await.unwrap();
        // it waits for half a second; the rest is for a machine that compiles
        // beside the tests. A connection has ten seconds to open
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{:?}",
            start.elapsed()
        );
        assert!(reflexive(&offer).is_empty());
    }
}

#[tokio::test]
async fn peers_that_ask_a_server_connect() {
    let (stun, _asked) = server(true).await;
    let (mut a, mut b) = (Peer::with(config(stun.clone())), Peer::with(config(stun)));
    connect(&mut a, &mut b).await;
}
