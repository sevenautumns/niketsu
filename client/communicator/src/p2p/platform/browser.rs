//! In a browser: a WebSocket to the relay. A page cannot be dialed, sees
//! nothing of the local network, and opens no NAT: it meets others over
//! WebRTC.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, SocketAddr};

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

/// Encrypted, as a page that came over `https` may open no other one. A
/// relay on the page's own machine, which only a test has, has no
/// certificate, and a browser lets a page reach that one unencrypted.
pub(crate) fn relay_addr(relay: &Relay) -> Multiaddr {
    let name = relay.name.as_str();
    let here = name == "localhost" || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    let websocket = match here {
        true => Protocol::Ws("/".into()),
        false => Protocol::Wss("/".into()),
    };
    Multiaddr::empty()
        .with(Protocol::Dns(name.into()))
        .with(Protocol::Tcp(relay.port))
        .with(websocket)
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

/// Never made: a page has no socket of its own.
pub(crate) enum Opening {}

/// A page has no socket to open a NAT from; whoever introduces it has it
/// meet the other over WebRTC.
pub(crate) fn open_nat(_port: u16, _other: SocketAddr) -> io::Result<Opening> {
    Err(io::ErrorKind::Unsupported.into())
}
