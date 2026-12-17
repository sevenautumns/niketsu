//! A libp2p transport over one WebRTC data channel, so that a browser can
//! reach a peer directly.
//!
//! Two peers trade an SDP offer and an SDP answer as text, by whatever way
//! they already have; this crate does not carry them. Each description holds
//! every address of its peer, so nothing trickles. ICE and DTLS then run
//! directly between the two, and they open one ordered, reliable data
//! channel. That channel is a byte stream, [`Connection`], which the caller
//! upgrades with noise and yamux as it does TCP: noise proves who is at the
//! other end, so nothing in a description has to be trusted.
//!
//! The one who offers dials, the one who answers listens:
//!
//! ```text
//! offerer                              answerer
//! let (offer, pending) = control.offer().await?;
//!                         ── offer ──▶
//!                                      let answer = control.answer(&offer).await?;
//!                                      // shows up in its transport as incoming
//!                         ◀── answer ──
//! let addr = pending.accept(&answer).await?;
//! swarm.dial(addr)?;
//! ```
//!
//! The address of a connection is `/webrtc/certhash/<the other's
//! certificate>`. It has no `/p2p-circuit` in it, so a connection is a
//! direct one. Nothing but this transport can dial it, and it can be dialed
//! once, right after [`PendingOffer::accept`] gave it.
//!
//! This is not libp2p's `/webrtc` protocol, which runs a substream over a
//! data channel of its own: no other libp2p speaks this one.

mod sdp;
mod stream;
mod transport;

#[cfg(not(target_arch = "wasm32"))]
mod native;
use std::sync::Arc;
use std::time::Duration;

use libp2p::Multiaddr;
#[cfg(not(target_arch = "wasm32"))]
use native as platform;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
use browser as platform;
pub use platform::Connection;
pub use transport::Transport;

/// The most one message on the channel holds. Both ends cut what they write
/// into messages of this size: RFC 8831 asks no more of a peer, and a
/// message is read whole.
const MESSAGE: usize = 16 * 1024;

/// The most written that has not reached the other end yet. A write waits
/// beyond it. What is unsent delays all that is written after it, a ping as
/// well: on 2 Mbit/s 64 KiB keep a ping under 1.1 s while a video streams,
/// 256 KiB made it 3 s. It still fills a link of 50 Mbit/s with a round trip
/// of 10 ms.
const MAX_UNSENT: usize = 64 * 1024;

/// How long an attempt may take to open, from the description that started
/// it. ICE usually takes well under a second.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// The label of the one data channel.
const LABEL: &str = "niketsu";

/// What the transport is made with.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// Asked for the address a peer behind a NAT is seen at from outside.
    /// Without it, such a peer is found in its own network alone.
    pub stun: Option<StunServer>,
}

/// A STUN server: a name or an IP address, and its UDP port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StunServer {
    pub name: String,
    pub port: u16,
}

/// Makes the transport, and what starts its connections.
pub fn new(config: Config) -> (Transport, Control) {
    let shared = Arc::new(transport::Shared::default());
    let control = Control {
        shared: shared.clone(),
        config: Arc::new(config),
    };
    (Transport::new(shared), control)
}

/// Makes offers and answers for the [`Transport`] it was made with.
#[derive(Clone)]
pub struct Control {
    shared: Arc<transport::Shared>,
    config: Arc<Config>,
}

impl Control {
    /// An offer, and what takes the answer to it.
    pub async fn offer(&self) -> Result<(String, PendingOffer), Error> {
        let (offer, offering) = platform::offer(&self.config).await?;
        let pending = PendingOffer {
            offering,
            shared: self.shared.clone(),
        };
        Ok((offer, pending))
    }

    /// The answer to another peer's offer. The connection shows up in the
    /// transport as an incoming one, and fails there if it does not open.
    pub async fn answer(&self, offer: &str) -> Result<String, Error> {
        let remote = sdp::check(offer)?;
        let (answer, opening) = platform::answer(&self.config, offer).await?;
        let local = sdp::check(&answer)?;
        self.shared.incoming(opening, local, remote)?;
        Ok(answer)
    }
}

/// An offer that waits for its answer. Dropped, it ends the attempt.
pub struct PendingOffer {
    offering: platform::Offering,
    shared: Arc<transport::Shared>,
}

impl PendingOffer {
    /// Takes the answer, and gives the address to dial at once.
    pub async fn accept(self, answer: &str) -> Result<Multiaddr, Error> {
        let remote = sdp::check(answer)?;
        let opening = self.offering.accept(answer).await?;
        self.shared.expect(remote.clone(), opening)?;
        Ok(remote)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A description of the other peer is not one this crate makes.
    #[error("not a description of ours: {0}")]
    Description(String),
    /// The other peer's WebRTC refused, or failed.
    #[error("WebRTC: {0}")]
    WebRtc(String),
    #[error("no address to be reached at")]
    NoAddress,
    #[error("the connection did not open in {OPEN_TIMEOUT:?}")]
    Timeout,
    #[error("no attempt waits at this address")]
    NotExpected,
    /// The attempt was given up, or its transport is gone.
    #[error("the attempt has ended")]
    Ended,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
