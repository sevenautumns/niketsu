//! The transport over loopback: two peers, each with a swarm of its own,
//! or their offers and answers alone. One binary, so that a change of the
//! crate links its tests once.

#![cfg(not(target_arch = "wasm32"))]

mod harness;

mod checks;
mod native;
mod stun;
