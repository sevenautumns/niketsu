//! On a desktop or a phone: QUIC and TCP, mDNS on the local network, and
//! packets that open a NAT.

use std::collections::HashMap;

use anyhow::Result;
use libp2p::core::Transport;
use libp2p::core::upgrade::Version;
use libp2p::identity::Keypair;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::{Multiaddr, PeerId, Swarm, SwarmBuilder, mdns, noise, quic, tcp, yamux};
use niketsu_core::communicator::Relay;
use tracing::debug;

use crate::p2p::Behaviour;
use crate::timing::{IDLE_CONNECTION_TIMEOUT, QUIC_HANDSHAKE_TIMEOUT, QUIC_IDLE_TIMEOUT};

mod nat;

pub(crate) use nat::{Opening, open_nat};

pub(crate) const LISTEN_ON: &[&str] = &[
    "/ip4/0.0.0.0/udp/0/quic-v1",
    "/ip4/0.0.0.0/tcp/0",
    "/ip6/::/udp/0/quic-v1",
    "/ip6/::/tcp/0",
];

pub(crate) fn relay_addr(relay: &Relay) -> Multiaddr {
    Multiaddr::empty()
        .with(Protocol::Dns(relay.name.as_str().into()))
        .with(Protocol::Udp(relay.port))
        .with(Protocol::QuicV1)
}

pub(crate) fn swarm(
    keypair: Keypair,
    local_network: bool,
    browser: bool,
) -> Result<(Swarm<Behaviour>, niketsu_webrtc::Control)> {
    let mut quic_config = quic::Config::new(&keypair);
    quic_config.handshake_timeout = QUIC_HANDSHAKE_TIMEOUT;
    quic_config.max_idle_timeout = QUIC_IDLE_TIMEOUT.as_millis() as u32;
    let (webrtc, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());

    let swarm = SwarmBuilder::with_existing_identity(keypair)
        .with_tokio()
        .with_tcp(
            tcp::Config::default(),
            noise::Config::new,
            yamux::Config::default,
        )?
        .with_quic_config(|_| quic_config)
        .with_other_transport(|key| {
            Ok(webrtc
                .upgrade(Version::V1Lazy)
                .authenticate(noise::Config::new(key)?)
                .multiplex(yamux::Config::default()))
        })?
        .with_dns()?
        .with_relay_client(noise::Config::new, yamux::Config::default)?
        .with_behaviour(|key, relay| Ok(Behaviour::new(key, relay, local_network, browser)?))?
        .with_swarm_config(|c| c.with_idle_connection_timeout(IDLE_CONNECTION_TIMEOUT))
        .build();
    Ok((swarm, control))
}

pub(crate) type LocalNetwork = Toggle<mdns::tokio::Behaviour>;

pub(crate) fn local_network(enabled: bool, me: PeerId) -> Result<LocalNetwork> {
    let mdns = enabled.then(|| mdns::tokio::Behaviour::new(mdns::Config::default(), me));
    Ok(mdns.transpose()?.into())
}

pub(crate) fn seen(event: mdns::Event) -> (HashMap<PeerId, Multiaddr>, Vec<PeerId>) {
    match event {
        mdns::Event::Discovered(nodes) => {
            debug!(?nodes, "mDNS discovered some nodes");
            // mDNS reports every local address of a peer; one dial is
            // enough.
            let mut preferred: HashMap<PeerId, Multiaddr> = HashMap::new();
            for (peer, addr) in nodes {
                match preferred.get(&peer) {
                    Some(known) if rank(known) <= rank(&addr) => {}
                    _ => {
                        preferred.insert(peer, addr);
                    }
                }
            }
            (preferred, Vec::new())
        }
        mdns::Event::Expired(nodes) => {
            let gone = nodes.into_iter().map(|(peer, _)| peer).collect();
            (HashMap::new(), gone)
        }
    }
}

/// Which of a peer's local addresses to dial first: TCP, then QUIC.
fn rank(addr: &Multiaddr) -> u8 {
    if addr.iter().any(|p| matches!(p, Protocol::Tcp(_))) {
        0
    } else if addr.iter().any(|p| matches!(p, Protocol::QuicV1)) {
        1
    } else {
        2
    }
}
