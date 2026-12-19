//! Where peers stand: a relay, and a home for each peer. A scenario places
//! its peers through them, so that the same scenario runs on loopback and in
//! the lab, a network of routers (`net/lab.rs`, Linux only).

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use niketsu_core::file_database::FileEntry;
use tokio::task::JoinHandle;

use crate::peer::{Peer, by_name};
use crate::relay::Relay;
use crate::stand_in::{MisleadingHost, OlderHost};

#[cfg(target_os = "linux")]
mod lab;

#[cfg(target_os = "linux")]
pub use lab::{Link, Nat, enter_user_namespace};

/// The network of a scenario, with the relay in it.
pub struct Net {
    relay: Relay,
    /// The routers the homes stand behind; none on loopback.
    #[cfg(target_os = "linux")]
    lab: Option<Arc<lab::Lab>>,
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
        Self {
            relay: start(),
            #[cfg(target_os = "linux")]
            lab: None,
        }
    }

    pub fn relay(&self) -> &Relay {
        &self.relay
    }

    /// A home of its own, for one peer or several. In the lab it stands
    /// behind a router of its own, see [`Net::lab`].
    pub fn home(&self) -> Home {
        Home {
            relay: self.relay.addr,
            mdns: false,
            #[cfg(target_os = "linux")]
            lab: self.lab.as_ref().map(lab::Lab::home),
        }
    }
}

/// Where peers stand. On loopback a home is nothing but the way to the
/// relay; in the lab it is a router, and a device behind it for each peer.
#[derive(Clone)]
pub struct Home {
    relay: SocketAddr,
    /// Whether its peers look for others in it by mDNS.
    mdns: bool,
    #[cfg(target_os = "linux")]
    lab: Option<lab::Place>,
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
        self.peer(name, files, "secret", false).await
    }

    /// Like [`Home::desktop`], for a peer that knows the room by `password`.
    pub async fn desktop_with_password(&self, name: &str, password: &str) -> Peer {
        self.peer(name, vec![], password, false).await
    }

    /// A peer in a browser's place: it listens nowhere, punches no holes,
    /// and meets others over WebRTC.
    pub async fn browser(&self, name: &str, files: Vec<FileEntry>) -> Peer {
        self.peer(name, files, "secret", true).await
    }

    /// A host as niketsu was before it met browsers, see [`OlderHost`].
    pub async fn older_host(&self) -> OlderHost {
        let relay = self.relay;
        self.place("older host", move || OlderHost::open(relay))
            .await
    }

    /// A host whose answers lead nowhere, see [`MisleadingHost`].
    pub async fn misleading_host(&self) -> MisleadingHost {
        let relay = self.relay;
        self.place("misleading host", move || MisleadingHost::open(relay))
            .await
    }

    async fn peer(&self, name: &str, files: Vec<FileEntry>, password: &str, browser: bool) -> Peer {
        let (relay, owned, password) = (self.relay, name.to_string(), password.to_string());
        let mdns = self.mdns;
        let start =
            move || async move { Peer::start(relay, &owned, files, &password, browser, mdns) };
        self.place(name, start).await
    }

    /// Runs `start` where `name` stands: on loopback here, in the lab on a
    /// device of its own behind the home's router, whose thread its tasks
    /// then run on.
    async fn place<T, F>(&self, name: &str, start: impl FnOnce() -> F + Send + 'static) -> T
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        #[cfg(target_os = "linux")]
        if let Some(place) = &self.lab {
            return place.run(name, start).await;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = name;
        start().await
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
        Home {
            relay: self.relay,
            mdns: false,
            #[cfg(target_os = "linux")]
            lab: None,
        }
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
