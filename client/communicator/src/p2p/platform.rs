//! What a platform has to reach other peers with, the one thing a browser
//! differs in. Each side has the same items:
//!
//! - `LISTEN_ON`: where this peer can be dialed, as soon as it runs
//! - `relay_addr`: where the relay is dialed
//! - `swarm`: the transports, with the [`Behaviour`](super::Behaviour) on top
//! - `LocalNetwork` and `local_network`: what finds peers on the local
//!   network, if it is wanted
//! - `seen`: what an event of it says, the peers that are there, each with
//!   the address to dial first, and those that are gone
//! - `Opening` and `open_nat`: the packets that open this peer's NAT for
//!   another, from the socket of its QUIC (see [`super::punch`])

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod native;

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::*;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::*;
