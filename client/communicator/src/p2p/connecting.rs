use std::collections::HashSet;

use anyhow::{Context, Result, anyhow};
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use libp2p::core::transport::ListenerId;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::{Swarm, SwarmEvent};
use libp2p::{PeerId, Stream, identify};
use libp2p_stream::OpenStreamError;
use niketsu_core::communicator::{IncomingMessage, OutgoingMessage, Relay};
use niketsu_core::room::RoomName;
use niketsu_webrtc::StunServer;
use tracing::{debug, info, warn};

use super::auth::{AuthDenied, AuthEvent};
use super::client::ClientRole;
use super::host::HostRole;
use super::line::{self, Line};
use super::meet::Meetings;
use super::member::Membership;
use super::{
    Behaviour, BehaviourEvent, ChunkRoutes, Role, SwarmExt, TransportBehaviourEvent, host_relay,
    platform,
};
use crate::timing::LISTENER_PATIENCE;

/// The relay does not answer, or its name leads nowhere. It is the user's
/// to set, so they are told where it was looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RelayUnreachable(String);

impl RelayUnreachable {
    pub(crate) fn at(relay: &Relay) -> Self {
        Self(format!("{}:{}", relay.name, relay.port))
    }
}

impl std::fmt::Display for RelayUnreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self(relay) = self;
        write!(
            f,
            "The relay {relay} cannot be reached. Check the relay and its port in the settings, \
             and your internet connection."
        )
    }
}

impl std::error::Error for RelayUnreachable {}

struct PeerInfo {
    relay: PeerId,
    host: Option<PeerId>,
    stun_port: Option<u16>,
    /// This peer's line to the relay.
    line: Stream,
}

/// Takes a fresh swarm into the room: listens, authenticates with the
/// relay, and learns from it which role this peer has there.
pub(crate) struct Setup {
    swarm: Swarm<Behaviour>,
    meetings: Meetings,
    relay: Relay,
    room: RoomName,
    password: String,
    core_receiver: tokio::sync::mpsc::UnboundedReceiver<OutgoingMessage>,
    message_sender: tokio::sync::mpsc::UnboundedSender<IncomingMessage>,
    chunk_routes: ChunkRoutes,
}

impl Setup {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        swarm: Swarm<Behaviour>,
        meetings: Meetings,
        relay: Relay,
        room: RoomName,
        password: String,
        core_receiver: tokio::sync::mpsc::UnboundedReceiver<OutgoingMessage>,
        message_sender: tokio::sync::mpsc::UnboundedSender<IncomingMessage>,
        chunk_routes: ChunkRoutes,
    ) -> Self {
        Self {
            swarm,
            meetings,
            relay,
            room,
            password,
            core_receiver,
            message_sender,
            chunk_routes,
        }
    }

    pub(crate) async fn run(mut self) -> Result<Box<dyn Role>> {
        // a browser is dialed nowhere
        if !self.meetings.browser() {
            let listeners = platform::LISTEN_ON
                .iter()
                .map(|addr| Ok(self.swarm.listen_on(addr.parse()?)?))
                .collect::<Result<HashSet<ListenerId>>>()?;
            self.await_listeners(listeners).await;
        }

        let mut relay_addr = platform::relay_addr(&self.relay);
        if let Some(peer) = self.relay.peer {
            relay_addr.push(Protocol::P2p(peer));
        }
        info!(%relay_addr, "Dialing relay");
        self.swarm
            .dial(relay_addr.clone())
            .with_context(|| RelayUnreachable::at(&self.relay))?;

        let peer_info = self.connect().await?;
        let local_peer_id = *self.swarm.local_peer_id();
        // the relay's name leads to it, and to its STUN server
        let stun = peer_info.stun_port.map(|port| StunServer {
            name: self.relay.name.to_string(),
            port,
        });
        self.meetings.set_stun(stun);

        let relay_with_peer = relay_addr
            .with_p2p(peer_info.relay)
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;

        let membership = Membership::new(self.room, self.password, &local_peer_id);
        let line = Line::carry(peer_info.line);

        let role: Box<dyn Role> = match peer_info.host {
            Some(host_peer_id) => {
                info!(%host_peer_id, "Asking the relay to meet the host");
                // where a browser and the host meet, to offer over WebRTC
                let host_circuit = relay_with_peer
                    .with(Protocol::P2pCircuit)
                    .with(Protocol::P2p(host_peer_id));
                let file_share = self.swarm.behaviour_mut().file_share.inner_mut();
                let local_network = file_share.local_network.is_enabled();
                Box::new(ClientRole::new(
                    self.swarm,
                    self.meetings,
                    line,
                    host_circuit,
                    membership,
                    host_peer_id,
                    local_network,
                    self.core_receiver,
                    self.message_sender,
                    self.chunk_routes,
                ))
            }
            None => {
                info!(%local_peer_id, "Listening on relay circuit as host");
                let reservation = self
                    .swarm
                    .listen_on(relay_with_peer.with(Protocol::P2pCircuit))
                    .context("Failed to listen on relay circuit")?;
                // before the reservation confirms the host's address, which
                // the host relay hands out
                self.swarm.behaviour_mut().transport.relay_server =
                    host_relay::serve(local_peer_id);
                Box::new(HostRole::new(
                    self.swarm,
                    self.meetings,
                    line,
                    membership,
                    local_peer_id,
                    peer_info.relay,
                    reservation,
                    self.core_receiver,
                    self.message_sender,
                    self.chunk_routes,
                ))
            }
        };

        info!(%local_peer_id, "Connection setup complete");
        Ok(role)
    }

    /// Waits until every listener has reported an address (or given up).
    ///
    /// A transport only dials from a listener's port once that listener has
    /// reported its address; until then the dial goes out from a fresh
    /// ephemeral port. The relay would then observe that port, and it is the
    /// only address DCUtR can hole-punch to — nobody listens there, so every
    /// punch fails and host and client never get the direct connection that
    /// messaging needs.
    async fn await_listeners(&mut self, mut pending: HashSet<ListenerId>) {
        let reported = async {
            while !pending.is_empty() {
                match self.swarm.select_next_some().await {
                    SwarmEvent::NewListenAddr { listener_id, .. }
                    | SwarmEvent::ListenerClosed { listener_id, .. } => {
                        pending.remove(&listener_id);
                    }
                    SwarmEvent::ListenerError { listener_id, error } => {
                        warn!(?listener_id, %error, "Listener failed");
                        pending.remove(&listener_id);
                    }
                    event => debug!(?event, "Event while waiting for listeners"),
                }
            }
        };
        if n0_future::time::timeout(LISTENER_PATIENCE, reported)
            .await
            .is_err()
        {
            warn!("Not every listener reported an address; dialing anyway");
        }
    }

    /// Opens the line once the relay identified, and asks for the room once
    /// the line is open: by the time the relay names this peer as a host to
    /// anyone, it has the line to introduce them on.
    async fn connect(&mut self) -> Result<PeerInfo> {
        let control = self
            .swarm
            .behaviour_mut()
            .messaging
            .inner_mut()
            .new_control();
        let mut opening: Option<(PeerId, BoxFuture<'static, _>)> = None;
        let mut line = None;
        loop {
            let opened = async {
                match &mut opening {
                    Some((relay, open)) => (*relay, open.await),
                    None => std::future::pending().await,
                }
            };
            let event = tokio::select! {
                event = self.swarm.select_next_some() => event,
                (relay, opened) = opened => {
                    opening = None;
                    line = Some(self.on_line_opened(relay, opened)?);
                    continue;
                }
            };
            match event {
                SwarmEvent::Behaviour(BehaviourEvent::Transport(
                    TransportBehaviourEvent::Identify(identify::Event::Received {
                        peer_id,
                        info: identify::Info { observed_addr, .. },
                        ..
                    }),
                )) => {
                    debug!(%observed_addr, %peer_id, "Relay identified");
                    // before a circuit opens, which takes the addresses known
                    // by then
                    self.swarm.seen_at(&observed_addr);
                    if opening.is_none() && line.is_none() {
                        let open = line::open(control.clone(), peer_id).boxed();
                        opening = Some((peer_id, open));
                    }
                }
                SwarmEvent::Behaviour(BehaviourEvent::Transport(
                    TransportBehaviourEvent::Auth(AuthEvent::Complete {
                        relay,
                        host,
                        stun_port,
                    }),
                )) => {
                    let line = line.take().context("The relay answered before the line")?;
                    return Ok(PeerInfo {
                        relay,
                        host,
                        stun_port,
                        line,
                    });
                }
                SwarmEvent::Behaviour(BehaviourEvent::Transport(
                    TransportBehaviourEvent::Auth(AuthEvent::Denied),
                )) => return Err(AuthDenied.into()),
                SwarmEvent::Behaviour(BehaviourEvent::Transport(
                    TransportBehaviourEvent::Auth(AuthEvent::Failed(err)),
                )) => return Err(err),
                SwarmEvent::OutgoingConnectionError { error, .. } => {
                    return Err(error).context(RelayUnreachable::at(&self.relay));
                }
                event => debug!(?event, "Event during connection setup"),
            }
        }
    }

    /// The line to `relay` is open, or why not; with it, the room is asked
    /// for.
    fn on_line_opened(
        &mut self,
        relay: PeerId,
        opened: Result<Stream, OpenStreamError>,
    ) -> Result<Stream> {
        match opened {
            Ok(line) => {
                debug!(%relay, "The line to the relay is open");
                self.swarm
                    .auth()
                    .initiate(relay, self.room.clone(), self.password.clone());
                Ok(line)
            }
            Err(OpenStreamError::UnsupportedProtocol(_)) => Err(anyhow!(
                "The relay keeps no line: it is older than this niketsu"
            )),
            Err(error) => Err(error).context(RelayUnreachable::at(&self.relay)),
        }
    }
}
