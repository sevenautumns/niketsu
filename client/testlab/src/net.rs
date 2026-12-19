//! What a router does to the port of a peer behind it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::relay::Relay;

/// Stands between one peer and the relay, which sees the peer at a port the
/// peer does not listen on. Only the relay gets through to the peer.
pub struct Nat {
    /// The relay, as the peer behind the NAT reaches it.
    pub relay: Relay,
    knocked: Arc<AtomicBool>,
}

impl Nat {
    pub async fn before(relay: &Relay) -> Self {
        let circuits = relay.circuits.clone();
        let bind = || tokio::net::UdpSocket::bind("127.0.0.1:0");
        let (inside, outside) = (bind().await.unwrap(), bind().await.unwrap());
        let relay = SocketAddr::from(([127, 0, 0, 1], relay.port));
        let port = inside.local_addr().unwrap().port();
        let knocked = Arc::new(AtomicBool::new(false));
        let knock = knocked.clone();
        let task = tokio::spawn(async move {
            let (mut sent, mut received) = (vec![0; 65_536], vec![0; 65_536]);
            let mut peer = None;
            loop {
                tokio::select! {
                    Ok((len, from)) = inside.recv_from(&mut sent) => {
                        peer = Some(from);
                        outside.send_to(&sent[..len], relay).await.ok();
                    }
                    Ok((len, from)) = outside.recv_from(&mut received) => match peer {
                        Some(peer) if from == relay => {
                            inside.send_to(&received[..len], peer).await.ok();
                        }
                        _ => knock.store(true, Ordering::Relaxed),
                    },
                }
            }
        });
        Self {
            relay: Relay {
                port,
                task,
                circuits,
            },
            knocked,
        }
    }

    /// Whether anyone but the relay sent something to the port the NAT
    /// opened for the peer, as a hole punch does.
    pub fn knocked(&self) -> bool {
        self.knocked.load(Ordering::Relaxed)
    }
}
