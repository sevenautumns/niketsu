//! Each side sends ICE's checks by itself, not only once the other's
//! arrive. Behind a NAT that is what lets the other's in: a side that waits
//! for them waits forever. On one machine, where everything arrives, two
//! peers connect all the same.

#![cfg(not(target_arch = "wasm32"))]

use std::time::Duration;

use niketsu_webrtc::{Config, new};
use tokio::net::UdpSocket;
use tokio::time::timeout;

/// Well below the time an attempt has to open.
const PROMPT: Duration = Duration::from_secs(2);

/// The description with `silent` as its peer's only address.
fn only_at(sdp: &str, silent: &UdpSocket) -> String {
    let port = silent.local_addr().unwrap().port();
    let candidate = format!("a=candidate:1 1 udp 2130706431 127.0.0.1 {port} typ host");
    let mut named = false;
    let mut out = String::new();
    for line in sdp.lines() {
        match line.starts_with("a=candidate:") {
            true if named => continue,
            true => {
                named = true;
                out += &candidate;
            }
            false => out += line,
        }
        out += "\r\n";
    }
    assert!(named, "{sdp}");
    out
}

async fn is_checked(silent: &UdpSocket) {
    let mut buf = [0; 2048];
    timeout(PROMPT, silent.recv(&mut buf))
        .await
        .expect("no check was sent")
        .unwrap();
}

#[tokio::test]
async fn the_one_who_answers_sends_checks_before_any_arrive() {
    let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (_offering, offers) = new(Config::default());
    let (_answering, answers) = new(Config::default());
    let (offer, _pending) = offers.offer().await.unwrap();
    answers.answer(&only_at(&offer, &silent)).await.unwrap();
    is_checked(&silent).await;
}

#[tokio::test]
async fn the_one_who_offers_sends_checks_before_any_arrive() {
    let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (_offering, offers) = new(Config::default());
    let (_answering, answers) = new(Config::default());
    let (offer, pending) = offers.offer().await.unwrap();
    let answer = answers.answer(&offer).await.unwrap();
    pending.accept(&only_at(&answer, &silent)).await.unwrap();
    is_checked(&silent).await;
}
