use async_trait::async_trait;
use libp2p::core::ConnectedPoint;
use libp2p::swarm::{ConnectionError, ConnectionId, DialError, Swarm, SwarmEvent};
use libp2p::{PeerId, ping};
use niketsu_core::communicator::{
    ConnectedMsg, HostRoundTripMsg, IncomingMessage, OutgoingMessage,
};
use niketsu_protocol::punch::{FromIntroducer, ToIntroducer};
use tracing::{debug, info, warn};

use super::line::Line;
use super::links::{Closed, Opened};
use super::meet::{Meetings, Missed};
use super::member::Membership;
use super::punch::Via;
use super::stream::StreamEvent;
use super::{
    Behaviour, BehaviourEvent, ChunkRoutes, HostLink, Role, Session, Stop, TransportBehaviourEvent,
};
use crate::messages::NiketsuMessage;

pub(crate) struct ClientRole {
    session: Session,
}

impl ClientRole {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        swarm: Swarm<Behaviour>,
        meetings: Meetings,
        line: Line,
        membership: Membership,
        host: PeerId,
        relay: PeerId,
        core_receiver: tokio::sync::mpsc::UnboundedReceiver<OutgoingMessage>,
        message_sender: tokio::sync::mpsc::UnboundedSender<IncomingMessage>,
        chunk_routes: ChunkRoutes,
    ) -> Self {
        // A client starts out asking the relay to meet its host, and is
        // connected once that led to a direct connection and its stream to
        // the host is open on it.
        line.say(ToIntroducer::Meet(host));
        let session = Session::new(
            swarm,
            meetings,
            line,
            membership,
            host,
            HostLink::meeting(),
            relay,
            core_receiver,
            message_sender,
            chunk_routes,
        );
        Self { session }
    }

    fn on_ping(&mut self, event: ping::Event) {
        let host = self.session.net.host;
        if event.peer != host {
            return;
        }

        match event.result {
            Ok(rtt) => self.session.forward(HostRoundTripMsg { rtt }),
            Err(error) => {
                warn!(%error, "Ping to host failed, closing connection");
                self.session.net.swarm.close_connection(event.connection);
            }
        }
    }

    /// Joins the room: opens the stream to the host on the direct
    /// connection that exists now. The line has served its purpose.
    fn on_host_linked(&mut self) {
        self.session.net.host_link = HostLink::Direct;
        self.session.streams.join(self.session.net.host);
        self.session.line = Line::none();
    }

    /// What the relay says of meeting the host. Without the host there is no
    /// room; the relay introduces this peer to nobody else.
    fn on_relay_said(&mut self, msg: FromIntroducer) {
        let host = self.session.net.host;
        if self.session.links.is_linked(&host) {
            return debug!(?msg, "Linked to the host already");
        }
        match msg {
            FromIntroducer::Dial { other, local } if other.peer == host => {
                self.session.punch_dial(other, local)
            }
            FromIntroducer::Offer(peer) if peer == host => {
                self.session.meet_offer(host, Via::Relay)
            }
            FromIntroducer::Answered { peer, answer } if peer == host => {
                self.session.meet_answered(host, answer)
            }
            FromIntroducer::NoWay(peer) if peer == host => {
                warn!(%host, "The relay knows no way to the host");
                self.session.net.stop(Stop::HostUnreachable);
            }
            FromIntroducer::Outdated(peer) if peer == host => {
                warn!(%host, "The host keeps no line: it is an older niketsu");
                self.session.net.stop(Stop::HostOutdated);
            }
            other => debug!(?other, "Not for a client to hear from the relay"),
        }
    }

    /// Without the host there is no room; another member is not needed for
    /// it, but what waits for it fails.
    fn on_missed_meeting(&mut self, missed: Missed) {
        let host = self.session.net.host;
        if self.session.links.is_linked(&missed.peer) {
            return;
        }
        match missed.peer == host {
            true => self.session.net.stop(Stop::HostUnreachable),
            false => self.session.fs_unmet(missed.peer),
        }
    }

    fn on_outgoing_connection_error(
        &mut self,
        connection_id: ConnectionId,
        peer_id: Option<PeerId>,
        error: DialError,
    ) {
        let host = self.session.net.host;
        // a punch dials again, until the time a guest waits is up
        let punching = self.session.punches.dials(&host);
        if peer_id == Some(host) && !self.session.links.is_linked(&host) && !punching {
            warn!(%error, %host, %connection_id, "Failed to reach the host");
            self.session.net.stop(Stop::HostUnreachable);
        } else {
            debug!(%error, ?peer_id, %connection_id, "Outgoing connection error");
        }
    }
}

#[async_trait]
impl Role for ClientRole {
    fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    fn on_opened(
        &mut self,
        peer_id: PeerId,
        connection_id: ConnectionId,
        endpoint: ConnectedPoint,
        opened: Opened,
    ) {
        match opened {
            Opened::Linked => {
                info!(%peer_id, %connection_id, ?endpoint, "Direct connection established");
                if peer_id == self.session.net.host {
                    self.on_host_linked();
                }
            }
            Opened::AnotherDirect => debug!(%peer_id, "Another direct connection established"),
        }
    }

    fn on_closed(
        &mut self,
        peer_id: PeerId,
        connection_id: ConnectionId,
        cause: Option<ConnectionError>,
        closed: Closed,
    ) {
        if peer_id == self.session.net.host {
            if closed == Closed::Unchanged {
                return;
            }
            warn!(?cause, %peer_id, %connection_id, "Connection to host closed");
            self.session.net.stop(Stop::HostLost);
        }
    }

    fn on_missed(&mut self, missed: Missed) {
        self.on_missed_meeting(missed);
    }

    /// A line that ends before the host is linked takes the way to it along.
    fn on_line(&mut self, msg: Option<FromIntroducer>) {
        match msg {
            Some(msg) => self.on_relay_said(msg),
            None if self.session.links.is_linked(&self.session.net.host) => {}
            None => {
                warn!("The line to the relay ended before the host was met");
                self.session.net.stop(Stop::RelayLost);
            }
        }
    }

    fn handle_swarm_event(&mut self, event: SwarmEvent<BehaviourEvent>) {
        use BehaviourEvent::*;
        use TransportBehaviourEvent as T;
        match event {
            SwarmEvent::Behaviour(Transport(T::Ping(e))) => self.on_ping(e),
            SwarmEvent::OutgoingConnectionError {
                connection_id,
                peer_id,
                error,
            } => self.on_outgoing_connection_error(connection_id, peer_id, error),
            other => debug!(event = ?other, "Received not captured event"),
        }
    }

    /// The client is connected once its stream to the host is open: the
    /// core hears of it before anything the host wrote, so it starts the
    /// connection afresh before it follows the room. When the stream ends
    /// the session ends as with a lost host, whatever the cause: the host
    /// turned the client down or dropped it, or a write did not get
    /// through. Whether the host applied what was written last is unknown
    /// then; the core connects anew and takes the room's state.
    fn on_stream_event(&mut self, event: StreamEvent) {
        match event {
            StreamEvent::Opened(host) => self.session.forward(ConnectedMsg { host }),
            StreamEvent::Refused(_) => {
                warn!("Failed to open the stream to the host");
                self.session.net.stop(Stop::HostUnreachable);
            }
            StreamEvent::Received(_, NiketsuMessage::RoomState(msg)) => self.session.forward(msg),
            StreamEvent::Received(_, NiketsuMessage::Line(msg)) => self.session.forward(msg),
            StreamEvent::Received(_, NiketsuMessage::Punched { punched }) => {
                if let Some(unmet) = self.session.introduced(*punched) {
                    self.session.fs_unmet(unmet);
                }
            }
            StreamEvent::Received(_, other) => debug!(?other, "Not for the host to send"),
            StreamEvent::Ended(_) => {
                warn!("The stream to the host ended; leaving the room");
                self.session.net.stop(Stop::HostLost);
            }
        }
    }

    fn handle_core_message(&mut self, msg: OutgoingMessage) -> Option<OutgoingMessage> {
        let OutgoingMessage::Intent(intent) = msg else {
            return Some(msg);
        };
        self.session.streams.send(intent.into(), |_| true);
        None
    }
}

/// A client role against a host played by the test over the memory
/// transport.
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures::StreamExt;
    use libp2p::core::transport::MemoryTransport;
    use libp2p::core::upgrade::Version;
    use libp2p::swarm::NetworkBehaviour;
    use libp2p::{Multiaddr, Stream, Transport, identify, noise, yamux};
    use libp2p_stream::IncomingStreams;
    use niketsu_core::chunk::ChunkRoute;
    use niketsu_core::communicator::{Intent, RoomStateMsg};
    use tokio::sync::mpsc::unbounded_channel;
    use tokio::time::timeout;

    use super::*;
    use crate::p2p::member::MemberTag;
    use crate::p2p::stream::{PROTOCOL, read_frame, write_frame};

    const ROOM: &str = "room";
    const PASSWORD: &str = "secret";
    const PATIENCE: Duration = Duration::from_secs(5);

    /// Where `swarm` listens once it listens at `addr`.
    async fn listen(swarm: &mut Swarm<impl NetworkBehaviour>, addr: Multiaddr) -> Multiaddr {
        let listener = swarm.listen_on(addr).expect("listen_on failed");
        let listening = async {
            loop {
                if let SwarmEvent::NewListenAddr {
                    listener_id,
                    address,
                } = swarm.select_next_some().await
                    && listener_id == listener
                {
                    return address;
                }
            }
        };
        timeout(PATIENCE, listening)
            .await
            .expect("no listen address within timeout")
    }

    /// In a module of its own for the `allow`: the streams have no events,
    /// and what the derive makes of that rustc reports as unreachable (see
    /// `derived` in `p2p/mod.rs`).
    #[allow(unreachable_code)]
    mod host_side {
        use super::*;

        /// What the host's side needs for the client to keep its
        /// connection: the room's streams, and pings. It tells where it
        /// listens, but punches no holes.
        #[derive(NetworkBehaviour)]
        pub(super) struct HostSide {
            pub(super) streams: libp2p_stream::Behaviour,
            pub(super) ping: ping::Behaviour,
            pub(super) identify: identify::Behaviour,
        }
    }
    use host_side::HostSide;

    fn swarm<B: NetworkBehaviour>(
        behaviour: impl FnOnce(&libp2p::identity::Keypair) -> B,
    ) -> Swarm<B> {
        libp2p::SwarmBuilder::with_new_identity()
            .with_tokio()
            .with_other_transport(|key| {
                Ok(MemoryTransport::default()
                    .upgrade(Version::V1)
                    .authenticate(noise::Config::new(key)?)
                    .multiplex(yamux::Config::default()))
            })
            .unwrap()
            .with_behaviour(|key| behaviour(key))
            .unwrap()
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(60)))
            .build()
    }

    /// A client role dialing the test's host side, and the test's ends of
    /// the channels to the client's core.
    struct Setup {
        /// Where the client's stream arrives, if the host side takes the
        /// room's streams.
        arriving: Option<IncomingStreams>,
        /// The peer id of the host side.
        host: PeerId,
        host_membership: Membership,
        /// The client's peer id.
        peer: PeerId,
        core: tokio::sync::mpsc::UnboundedSender<OutgoingMessage>,
        to_core: tokio::sync::mpsc::UnboundedReceiver<IncomingMessage>,
        /// Why the client's session ended, once it has.
        run: tokio::task::JoinHandle<Stop>,
    }

    impl Setup {
        /// The client's stream once it presented the client's tag.
        async fn accept(&mut self) -> Stream {
            let arriving = self.arriving.as_mut().unwrap();
            let (from, mut stream) = timeout(PATIENCE, arriving.next())
                .await
                .expect("the client never opened its stream")
                .unwrap();
            assert_eq!(from, self.peer);
            let tag: MemberTag = timeout(PATIENCE, read_frame(&mut stream))
                .await
                .expect("the client never presented its tag")
                .unwrap();
            assert!(self.host_membership.admits(&self.peer, &tag));
            stream
        }

        /// What the core hears next beside the round trips the pings
        /// measure.
        async fn heard(&mut self) -> IncomingMessage {
            let next = async {
                loop {
                    match self.to_core.recv().await.unwrap() {
                        IncomingMessage::HostRoundTrip(_) => continue,
                        msg => return msg,
                    }
                }
            };
            timeout(PATIENCE, next)
                .await
                .expect("the core hears nothing")
        }
    }

    /// A host side and the address it listens on.
    async fn host_side() -> (Swarm<HostSide>, Multiaddr) {
        let mut host_side = swarm(|key| HostSide {
            streams: libp2p_stream::Behaviour::new(),
            ping: ping::Behaviour::default(),
            identify: identify::Behaviour::new(identify::Config::new(
                "/test/1".into(),
                key.public(),
            )),
        });
        let addr = listen(&mut host_side, "/memory/0".parse().unwrap()).await;
        (host_side, addr)
    }

    /// A client dialing a host side that takes the room's streams if
    /// `accepts`.
    async fn start(accepts: bool) -> Setup {
        let (host_side, addr) = host_side().await;
        join(host_side, addr, accepts)
    }

    /// A client dialing `host_side` at `addr`.
    fn join(mut host_side: Swarm<HostSide>, addr: Multiaddr, accepts: bool) -> Setup {
        let host = *host_side.local_peer_id();
        let addr = addr.with_p2p(host).unwrap();
        let host_membership = Membership::new(ROOM.into(), PASSWORD.into(), &host);
        let mut control = host_side.behaviour_mut().streams.new_control();
        let arriving = accepts.then(|| control.accept(PROTOCOL).unwrap());
        tokio::spawn(async move {
            loop {
                host_side.select_next_some().await;
            }
        });

        let mut client = swarm(|key| Behaviour::new(key, false, false).unwrap());
        let peer = *client.local_peer_id();
        client.dial(addr).unwrap();
        let (core, core_receiver) = unbounded_channel();
        let (message_sender, to_core) = unbounded_channel();
        let routes = ChunkRoutes {
            fetch: ChunkRoute::default(),
            provide: ChunkRoute::default(),
        };
        let membership = Membership::new(ROOM.into(), PASSWORD.into(), &peer);
        let mut role = ClientRole::new(
            client,
            Meetings::none(),
            Line::none(),
            membership,
            host,
            PeerId::random(),
            core_receiver,
            message_sender,
            routes,
        );
        let run = tokio::spawn(async move { role.run().await });
        Setup {
            arriving,
            host,
            host_membership,
            peer,
            core,
            to_core,
            run,
        }
    }

    fn line(message: &str) -> Intent {
        Intent::Chat(message.into())
    }

    /// The client joins by opening its stream with its member tag, and its
    /// intents, chat lines among them, reach the host in the order the
    /// core sent them.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_client_joins_with_its_tag_and_its_intents_arrive_in_order() {
        let mut setup = start(true).await;
        let mut stream = setup.accept().await;
        let connected = setup.heard().await;
        assert!(
            matches!(
                connected,
                IncomingMessage::Connected(ConnectedMsg { host }) if host == setup.host
            ),
            "{connected:?}"
        );

        let sent = [
            Intent::Pause,
            line("one"),
            Intent::Speed(1.5),
            Intent::Start,
            line("two"),
        ];
        for intent in &sent {
            setup.core.send(intent.clone().into()).unwrap();
        }
        for intent in sent {
            let msg: NiketsuMessage = timeout(PATIENCE, read_frame(&mut stream))
                .await
                .expect("the client stopped sending")
                .unwrap();
            assert_eq!(msg, intent.into());
        }
    }

    /// The core hears of the connection before the host's first message,
    /// also when the host writes it the moment the stream arrives, so
    /// starting the connection afresh does not wipe what the host sent.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_core_hears_of_the_connection_before_the_hosts_first_message() {
        let mut setup = start(true).await;
        let mut stream = setup.accept().await;
        let state = RoomStateMsg {
            jumps: 3,
            ..Default::default()
        };
        let first = NiketsuMessage::RoomState(state.clone());
        write_frame(&mut stream, &first).await.unwrap();

        let connected = setup.heard().await;
        assert!(
            matches!(connected, IncomingMessage::Connected(_)),
            "the core first hears of the connection: {connected:?}"
        );
        let followed = setup.heard().await;
        assert!(
            matches!(&followed, IncomingMessage::RoomState(m) if *m == state),
            "then the host's first message: {followed:?}"
        );
    }

    /// When the host ends the stream, the client's session ends as with a
    /// lost host, and an intent the core sent meanwhile goes with it.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_client_leaves_a_host_that_ends_its_stream() {
        let mut setup = start(true).await;
        let stream = setup.accept().await;
        setup.heard().await;
        drop(stream);
        // the session may already have ended and taken its receiver along
        let _ = setup.core.send(Intent::Pause.into());
        let stop = timeout(PATIENCE, &mut setup.run).await;
        assert_eq!(stop.unwrap().unwrap(), Stop::HostLost);
    }

    /// A peer that takes no streams of the room hosts none: the client
    /// never is connected, and its session ends with an unreachable host.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_client_gives_up_on_a_peer_that_hosts_no_room() {
        let mut setup = start(false).await;
        let stop = timeout(PATIENCE, &mut setup.run).await;
        assert_eq!(stop.unwrap().unwrap(), Stop::HostUnreachable);
        while let Ok(msg) = setup.to_core.try_recv() {
            assert!(
                matches!(msg, IncomingMessage::HostRoundTrip(_)),
                "the core heard of a room: {msg:?}"
            );
        }
    }
}
