//! Where peers stand: a relay, and a home for each peer. A scenario places
//! its peers through them, so that a network with routers between them can
//! take the place of loopback without a change to the scenario.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use niketsu_core::file_database::FileEntry;
use tokio::task::JoinHandle;

use crate::peer::{Peer, by_name};
use crate::relay::Relay;
use crate::stand_in::{MisleadingHost, OlderHost};

/// The network of a scenario, with the relay in it.
pub struct Net {
    relay: Relay,
}

impl Net {
    /// Every peer on loopback, where each reaches every other.
    pub async fn loopback() -> Self {
        Self::loopback_with(Relay::start).await
    }

    /// Like [`Net::loopback`], with the relay that `start` starts: one of
    /// [`Relay`]'s other kinds. Sent, as a network of routers starts it
    /// where the relay stands.
    pub async fn loopback_with(start: impl FnOnce() -> Relay + Send + 'static) -> Self {
        Self { relay: start() }
    }

    pub fn relay(&self) -> &Relay {
        &self.relay
    }

    /// A home of its own, for one peer or several.
    pub fn home(&self) -> Home {
        Home {
            relay: self.relay.addr,
        }
    }
}

/// Where peers stand. On loopback a home is nothing but the way to the
/// relay.
#[derive(Debug, Clone)]
pub struct Home {
    relay: SocketAddr,
}

impl Home {
    /// A desktop that joins the scenario's room. The first to arrive
    /// becomes the host, see [`Peer::hosting`]. The peer knows `files` by
    /// name only; nothing is on disk.
    pub async fn desktop(&self, name: &str, files: &[&str]) -> Peer {
        self.desktop_with_files(name, by_name(files)).await
    }

    /// Like [`Home::desktop`], for a peer whose files exist on disk.
    pub async fn desktop_with_files(&self, name: &str, files: Vec<FileEntry>) -> Peer {
        Peer::start(self.relay, name, files, "secret", false)
    }

    /// Like [`Home::desktop`], for a peer that knows the room by `password`.
    pub async fn desktop_with_password(&self, name: &str, password: &str) -> Peer {
        Peer::start(self.relay, name, vec![], password, false)
    }

    /// A peer in a browser's place: it listens nowhere, punches no holes,
    /// and meets others over WebRTC.
    pub async fn browser(&self, name: &str, files: Vec<FileEntry>) -> Peer {
        Peer::start(self.relay, name, files, "secret", true)
    }

    /// A host as niketsu was before it met browsers, see [`OlderHost`].
    pub async fn older_host(&self) -> OlderHost {
        OlderHost::open(self.relay).await
    }

    /// A host whose answers lead nowhere, see [`MisleadingHost`].
    pub async fn misleading_host(&self) -> MisleadingHost {
        MisleadingHost::open(self.relay).await
    }
}

/// Plays a NAT on loopback: a UDP forwarder between one peer and the relay,
/// which sees the peer at a port the peer does not listen on. Only the relay
/// gets through to the peer.
pub struct Forwarder {
    /// Where the peer behind it reaches the relay.
    relay: SocketAddr,
    task: JoinHandle<()>,
    knocked: Arc<AtomicBool>,
}

impl Forwarder {
    pub async fn before(relay: &Relay) -> Self {
        let bind = || tokio::net::UdpSocket::bind("127.0.0.1:0");
        let (inside, outside) = (bind().await.unwrap(), bind().await.unwrap());
        let relay = relay.addr;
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
            relay: SocketAddr::from(([127, 0, 0, 1], port)),
            task,
            knocked,
        }
    }

    /// A home behind the forwarder.
    pub fn home(&self) -> Home {
        Home { relay: self.relay }
    }

    /// Whether anyone but the relay sent something to the port the
    /// forwarder opened for the peer, as a hole punch does.
    pub fn knocked(&self) -> bool {
        self.knocked.load(Ordering::Relaxed)
    }
}

impl Drop for Forwarder {
    fn drop(&mut self) {
        self.task.abort();
    }
}
