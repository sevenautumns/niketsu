//! In a browser: a WebSocket to the relay. A page cannot be dialed and sees
//! nothing of the local network.

use std::collections::HashMap;
use std::convert::Infallible;

use anyhow::Result;
use libp2p::core::Transport;
use libp2p::core::upgrade::Version;
use libp2p::identity::Keypair;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::dummy;
use libp2p::{Multiaddr, PeerId, Swarm, SwarmBuilder, noise, websocket_websys, yamux};
use niketsu_core::communicator::Relay;

use crate::p2p::Behaviour;
use crate::timing::IDLE_CONNECTION_TIMEOUT;

pub(crate) const LISTEN_ON: &[&str] = &[];

/// Encrypted, as a page that came over `https` may open no other one.
pub(crate) fn relay_addr(relay: &Relay) -> Multiaddr {
    Multiaddr::empty()
        .with(Protocol::Dns(relay.name.as_str().into()))
        .with(Protocol::Tcp(relay.port))
        .with(Protocol::Wss("/".into()))
}

pub(crate) fn swarm(
    keypair: Keypair,
    local_network: bool,
    browser: bool,
) -> Result<(Swarm<Behaviour>, niketsu_webrtc::Control)> {
    let (webrtc, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());
    let swarm = SwarmBuilder::with_existing_identity(keypair)
        .with_wasm_bindgen()
        .with_other_transport(|key| {
            Ok(websocket_websys::Transport::default()
                .upgrade(Version::V1Lazy)
                .authenticate(noise::Config::new(key)?)
                .multiplex(yamux::Config::default()))
        })?
        .with_other_transport(|key| {
            Ok(webrtc
                .upgrade(Version::V1Lazy)
                .authenticate(noise::Config::new(key)?)
                .multiplex(yamux::Config::default()))
        })?
        .with_relay_client(noise::Config::new, yamux::Config::default)?
        .with_behaviour(|key, relay| Ok(Behaviour::new(key, relay, local_network, browser)?))?
        .with_swarm_config(|c| c.with_idle_connection_timeout(IDLE_CONNECTION_TIMEOUT))
        .build();
    Ok((swarm, control))
}

/// Never enabled.
pub(crate) type LocalNetwork = Toggle<dummy::Behaviour>;

pub(crate) fn local_network(_enabled: bool, _me: PeerId) -> Result<LocalNetwork> {
    Ok(None.into())
}

pub(crate) fn seen(event: Infallible) -> (HashMap<PeerId, Multiaddr>, Vec<PeerId>) {
    match event {}
}
