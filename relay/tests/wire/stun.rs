//! A peer of niketsu asks the relay where it is seen from outside.

use std::net::SocketAddr;
use std::sync::Arc;

use niketsu_relay::config::Config;
use niketsu_relay::relay::Relay;
use niketsu_webrtc::StunServer;
use tokio::net::UdpSocket;

fn relay(stun_port: u16) -> Relay {
    let config = Config {
        port: 0,
        stun_port,
        websocket_port: 0,
        ..Config::default()
    };
    Relay::new(libp2p::identity::Keypair::generate_ed25519(), &config).unwrap()
}

/// A NAT in front of `server`, for one peer: what it sends there comes
/// from another socket. Its address for the peer, and where it is seen.
async fn nat(server: SocketAddr) -> (SocketAddr, SocketAddr) {
    let bind = || UdpSocket::bind("127.0.0.1:0");
    let (inside, outside) = (Arc::new(bind().await.unwrap()), bind().await.unwrap());
    let addrs = (inside.local_addr().unwrap(), outside.local_addr().unwrap());
    tokio::spawn(async move {
        let mut buf = vec![0; 2048];
        let (n, peer) = inside.recv_from(&mut buf).await.unwrap();
        outside.send_to(&buf[..n], server).await.unwrap();
        let n = outside.recv(&mut buf).await.unwrap();
        inside.send_to(&buf[..n], peer).await.unwrap();
    });
    addrs
}

/// The address of each reflexive candidate.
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
async fn a_peer_learns_from_the_relay_where_it_is_seen() {
    let mut relay = relay(0);
    let port = relay.stun_port().unwrap();
    tokio::spawn(async move { relay.run().await });

    let (to_nat, seen) = nat(SocketAddr::from(([127, 0, 0, 1], port))).await;
    let stun = StunServer {
        name: to_nat.ip().to_string(),
        port: to_nat.port(),
    };
    let config = niketsu_webrtc::Config {
        stun: Some(stun),
        ..niketsu_webrtc::Config::default()
    };
    let (_transport, control) = niketsu_webrtc::new(config);
    let (offer, _pending) = control.offer().await.unwrap();
    assert_eq!(reflexive(&offer), [seen.to_string()]);
}

#[tokio::test]
async fn a_taken_port_leaves_the_relay_without_stun() {
    // of IPv6 and IPv4, as Linux has it
    let taken = std::net::UdpSocket::bind("[::]:0").unwrap();
    let relay = relay(taken.local_addr().unwrap().port());
    assert_eq!(relay.stun_port(), None);
}
