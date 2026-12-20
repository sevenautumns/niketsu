//! How long the communicator waits for what. Values that bound one another
//! are derived from each other here.

use std::time::Duration;

/// The least time between two attempts to connect to the relay.
pub(crate) const RECONNECT_INTERVAL: Duration = Duration::from_millis(500);

/// The most time between two attempts to connect to the relay. Every failed
/// attempt doubles the time to the next one up to this, so a relay that is
/// down is not asked twice a second.
pub(crate) const MAX_RECONNECT_INTERVAL: Duration = Duration::from_secs(30);
const _: () = assert!(RECONNECT_INTERVAL.as_millis() < MAX_RECONNECT_INTERVAL.as_millis());

/// How long a connection attempt may take from the start until the relay
/// has authenticated this peer: waiting for the listeners, dialing the
/// relay and the auth request.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Upper bound on waiting for the listeners before dialing the relay. They
/// normally report within milliseconds.
pub(crate) const LISTENER_PATIENCE: Duration = Duration::from_secs(2);
const _: () = assert!(LISTENER_PATIENCE.as_millis() < CONNECT_TIMEOUT.as_millis());

/// The auth request runs inside the connection attempt, so it gets no more
/// than all of it.
pub(crate) const AUTH_TIMEOUT: Duration = CONNECT_TIMEOUT;

/// How long a guest waits for a direct connection to its host, from the
/// moment it asks the relay to meet it, before it gives up and starts over.
/// It dials the host when the host's NAT is open, and again after each of
/// [`REDIALS`], each dial taking up to a QUIC handshake.
pub(crate) const DIRECT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// A browser meets its host over WebRTC, over a circuit of the public relay,
/// which must not cut the circuit before the browser gives up.
#[cfg(test)]
const _: () = assert!(
    DIRECT_CONNECT_TIMEOUT.as_millis() < niketsu_relay::timing::CIRCUIT_DURATION.as_millis()
);

/// When a peer dials another again whose NAT was opened for it, counted from
/// its first dial, as long as no direct connection came about: by then the
/// other's packets go further (see [`HOPS`]), in case a NAT on that side was
/// beyond the first.
pub(crate) const REDIALS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(7),
];

#[cfg(not(target_arch = "wasm32"))]
const _: () = assert!(
    REDIALS[2].as_millis() + QUIC_HANDSHAKE_TIMEOUT.as_millis()
        < DIRECT_CONNECT_TIMEOUT.as_millis()
);

/// How many hops the packets that open a NAT last, and how long until the
/// next ones go further (`platform/native/nat.rs`). The first die before
/// they reach the other's router; each round of [`REDIALS`] comes after the
/// packets went further.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const HOPS: [(std::ops::RangeInclusive<u32>, Duration); 3] = [
    (2..=4, Duration::from_millis(800)),
    (2..=6, Duration::from_millis(1800)),
    (2..=9, Duration::from_millis(3000)),
];

#[cfg(not(target_arch = "wasm32"))]
const _: () = {
    let (first, second, third) = (HOPS[0].1, HOPS[1].1, HOPS[2].1);
    assert!(first.as_millis() < REDIALS[0].as_millis());
    assert!(first.as_millis() + second.as_millis() < REDIALS[1].as_millis());
    assert!(first.as_millis() + second.as_millis() + third.as_millis() < REDIALS[2].as_millis());
};

/// After [`HOPS`], packets that go all the way: so many, one every so
/// often, until the other is connected.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const ALL_THE_WAY: (u32, Duration) = (20, Duration::from_millis(200));

/// Where libp2p opens the NAT, without the TTL, how long a peer waits
/// before it says the NAT is open: libp2p does not say when it has sent.
pub(crate) const LIBP2P_OPENS: Duration = Duration::from_millis(50);

/// How long a file request may take. It is sent right away and waits for
/// the hole punch to the provider, so this is the punch budget of a file
/// share.
pub(crate) const FILE_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a circuit over the host's relay may live. Such a circuit is
/// only the rendezvous for a file share's hole punch, so it only needs to
/// outlast the punch budget.
pub(crate) const HOST_CIRCUIT_DURATION: Duration = FILE_REQUEST_TIMEOUT.saturating_mul(2);

/// How long a reservation on the host's relay lasts before the client
/// renews it.
pub(crate) const HOST_RESERVATION_DURATION: Duration = Duration::from_secs(3600);

/// How long the room's stream may take to open, to present its tag, and
/// to take one message. A stream that takes longer ends.
pub(crate) const MESSAGE_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a QUIC handshake may take.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const QUIC_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a QUIC connection may stay silent before it is dropped.
pub(crate) const QUIC_IDLE_TIMEOUT: Duration = Duration::from_secs(5);

/// How often peers ping each other. Pings also keep QUIC connections from
/// going idle.
pub(crate) const PING_INTERVAL: Duration = Duration::from_secs(1);
const _: () = assert!(PING_INTERVAL.as_millis() < QUIC_IDLE_TIMEOUT.as_millis());

/// How long a ping may wait for its answer.
pub(crate) const PING_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the swarm keeps a connection that no protocol needs.
pub(crate) const IDLE_CONNECTION_TIMEOUT: Duration = Duration::from_secs(10);
