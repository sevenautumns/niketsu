//! The real relay server on a free loopback port.

use std::net::{SocketAddr, UdpSocket};

use libp2p::identity::Keypair;
use tokio::task::JoinHandle;

use crate::log;

pub struct Relay {
    /// Where peers reach it.
    pub(crate) addr: SocketAddr,
    task: JoinHandle<()>,
}

impl Relay {
    pub fn start() -> Self {
        Self::started(true, 0)
    }

    /// A relay as an older one is, which tells no STUN server.
    pub fn without_stun() -> Self {
        Self::started(false, 0)
    }

    /// A relay that a page reaches with a WebSocket at `port`.
    pub fn taking_websockets(port: u16) -> Self {
        Self::started(true, port)
    }

    /// A relay as niketsu's was before it introduced peers over their
    /// lines, which keeps none.
    pub fn older() -> Self {
        log(false);
        let port = UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], port)),
            task: crate::stand_in::older_relay(port),
        }
    }

    /// Without a `websocket_port`, at one that is free.
    fn started(stun: bool, websocket_port: u16) -> Self {
        log(false);
        // a port of IPv4 and IPv6 alike, as Linux has it, which the relay
        // finds taken
        let taken = UdpSocket::bind("[::]:0").unwrap();
        let stun_port = match stun {
            // what is free
            true => 0,
            false => taken.local_addr().unwrap().port(),
        };
        let keypair = Keypair::generate_ed25519();
        // The relay takes one port number for all its listeners, so ask the
        // system for a free one first. Free for one listener is not free for
        // all of them, and scenarios run in parallel, hence the retries.
        let (port, mut relay) = (0..10)
            .find_map(|_| {
                let port = UdpSocket::bind("127.0.0.1:0")
                    .ok()?
                    .local_addr()
                    .ok()?
                    .port();
                let config = niketsu_relay::config::Config {
                    port,
                    stun_port,
                    websocket_port,
                    ..Default::default()
                };
                let relay = niketsu_relay::relay::Relay::new(keypair.clone(), &config).ok()?;
                Some((port, relay))
            })
            .expect("relay failed to start");
        assert_eq!(relay.stun_port().is_some(), stun);
        let task = tokio::spawn(async move { relay.run().await });
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], port)),
            task,
        }
    }

    /// The same relay, which peers reach at `ip`, where it stands in the
    /// lab, and not on loopback.
    #[cfg(target_os = "linux")]
    pub(crate) fn at(mut self, ip: std::net::Ipv4Addr) -> Self {
        self.addr.set_ip(ip.into());
        self
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}
