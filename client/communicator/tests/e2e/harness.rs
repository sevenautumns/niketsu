use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arcstr::ArcStr;
use async_trait::async_trait;
use futures::StreamExt;
use futures::future::BoxFuture;
use libp2p::Multiaddr;
use libp2p::identity::Keypair;
use libp2p::multiaddr::Protocol;
use libp2p::swarm::SwarmEvent;
use niketsu_communicator::P2PCommunicator;
use niketsu_core::builder::CoreBuilder;
use niketsu_core::chunk::{ChunkRoute, FetchRoute};
use niketsu_core::communicator::CommunicatorTrait;
use niketsu_core::config::Config;
use niketsu_core::file_database::{
    FileDatabaseEvent, FileDatabaseTrait, FileEntry, FileStore, Location, OpeningFile, open_path,
};
use niketsu_core::player::{
    MediaPlayerEvent, MediaPlayerTrait, PlayerFailed, PlayerLoaded, PlayerPause,
    PlayerPositionChange, PlayerStart, Source,
};
use niketsu_core::playlist::file::PlaylistBrowser;
use niketsu_core::playlist::handler::PlaylistHandler;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::{RoomName, UserList};
use niketsu_core::storage::Storage;
use niketsu_core::stream::{Cancel, ReadError, Reader};
use niketsu_core::ui::{RoomStatus, UiModel, UiState, UserInterfaceEvent};
use niketsu_core::user::UserStatus;
use niketsu_core::video_provider::VideoProvider;
use niketsu_protocol::{AUTH_PROTOCOL, AuthRequest, AuthResponse};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// How long a scenario waits for the network to deliver. Generous, because
/// joining a room takes a relay round trip and a hole punch; a passing
/// scenario never waits this long.
const PATIENCE: Duration = Duration::from_secs(30);

/// Waits until `holds`, panicking with `what` if the network never gets
/// there.
pub async fn eventually(what: &str, holds: impl Fn() -> bool) {
    within(PATIENCE, what, holds).await
}

/// Like [`eventually`], for what has to come about before `patience` is up.
pub async fn within(patience: Duration, what: &str, holds: impl Fn() -> bool) {
    let deadline = Instant::now() + patience;
    while !holds() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Counts the offers to meet over WebRTC by what the communicator logs, and
/// with `E2E_LOG` set, every peer of the scenario logs to stderr, which the
/// test runner shows for a failing scenario.
fn log() {
    let stderr = std::env::var_os("E2E_LOG").is_some().then(|| {
        let filter = Targets::new()
            .with_target("niketsu", Level::DEBUG)
            .with_target("libp2p_swarm", Level::DEBUG);
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(filter)
    });
    let offers = Offers.with_filter(Targets::new().with_target(MEET, Level::INFO));
    tracing_subscriber::registry()
        .with(stderr)
        .with(offers)
        .try_init()
        .ok();
}

/// Where the communicator meets peers over WebRTC, and what it logs as it
/// makes an offer.
const MEET: &str = "niketsu_communicator::p2p::meet";
const OFFERING: &str = "Offering to meet over WebRTC";

/// The peers offers were made to, by every peer of the process.
static OFFERED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How many offers to meet over WebRTC `peer` was made.
pub fn offers_to(peer: &Peer) -> usize {
    let offered = OFFERED.lock().unwrap();
    offered.iter().filter(|to| **to == peer.id).count()
}

struct Offers;

impl<S: tracing::Subscriber> Layer<S> for Offers {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        #[derive(Default)]
        struct Fields {
            message: String,
            peer: String,
        }
        impl tracing::field::Visit for Fields {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                match field.name() {
                    "message" => self.message = format!("{value:?}"),
                    "peer" => self.peer = format!("{value:?}"),
                    _ => {}
                }
            }
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.message == OFFERING {
            OFFERED.lock().unwrap().push(fields.peer);
        }
    }
}

// ------------------------------------------------------------------
// Relay: the real relay server on a free loopback port.
// ------------------------------------------------------------------

pub struct Relay {
    port: u16,
    task: JoinHandle<()>,
    circuits: Arc<AtomicUsize>,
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
    #[cfg_attr(test, expect(dead_code, reason = "for the example desk"))]
    pub fn taking_websockets(port: u16) -> Self {
        Self::started(true, port)
    }

    /// Without a `websocket_port`, at one that is free.
    fn started(stun: bool, websocket_port: u16) -> Self {
        log();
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
        let circuits = relay.circuits();
        let task = tokio::spawn(async move { relay.run().await });
        Self {
            port,
            task,
            circuits,
        }
    }

    /// How many circuits through the relay are open.
    pub fn circuits(&self) -> usize {
        self.circuits.load(Ordering::Relaxed)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

// ------------------------------------------------------------------
// Fake hosts: the room's host as niketsu was before it met browsers, and
// one whose answers lead nowhere.
// ------------------------------------------------------------------

/// An offer to meet over WebRTC as it goes over the circuit.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Offer {
    /// The member tag, which this host does not check.
    #[serde(rename = "tag")]
    _tag: String,
    msg: String,
}

type Meet = libp2p::request_response::cbor::Behaviour<Offer, Result<String, String>>;

/// In a module of its own for the `allow`: what the derive makes of a
/// relay client rustc reports as unreachable.
#[allow(unreachable_code)]
mod older {
    use super::*;

    #[derive(libp2p::swarm::NetworkBehaviour)]
    pub(super) struct OlderBehaviour {
        pub(super) relay_client: libp2p::relay::client::Behaviour,
        pub(super) identify: libp2p::identify::Behaviour,
        pub(super) ping: libp2p::ping::Behaviour,
        pub(super) auth: libp2p::request_response::cbor::Behaviour<AuthRequest, AuthResponse>,
        pub(super) meet: libp2p::swarm::behaviour::toggle::Toggle<Meet>,
    }
}
use older::{OlderBehaviour, OlderBehaviourEvent};

/// Opens the room at the relay and waits on its circuit, but speaks none of
/// what a browser needs to reach it.
pub struct OlderHost(JoinHandle<()>);

impl OlderHost {
    pub async fn open(relay: &Relay) -> Self {
        Self(fake_host(relay, None).await)
    }
}

/// Answers an offer to meet over WebRTC with a certificate that is not its
/// own: the dial fails while the circuit is still open.
pub struct MisleadingHost {
    task: JoinHandle<()>,
    offers: Arc<AtomicUsize>,
}

impl MisleadingHost {
    pub async fn open(relay: &Relay) -> Self {
        let offers = Arc::new(AtomicUsize::new(0));
        let task = fake_host(relay, Some(offers.clone())).await;
        Self { task, offers }
    }

    /// How many offers it was made.
    pub fn offers(&self) -> usize {
        self.offers.load(Ordering::Relaxed)
    }
}

impl Drop for MisleadingHost {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The same answer, with another certificate's fingerprint.
fn mislead(answer: &str) -> String {
    let (before, after) = answer
        .split_once("a=fingerprint:sha-256 ")
        .expect("an answer has a fingerprint");
    let first = match &after[..2] {
        "00" => "01",
        _ => "00",
    };
    format!("{before}a=fingerprint:sha-256 {first}{}", &after[2..])
}

/// With `offers`, it counts the offers it answers.
async fn fake_host(relay: &Relay, offers: Option<Arc<AtomicUsize>>) -> JoinHandle<()> {
    let (webrtc, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());
    let mut swarm = libp2p::SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_quic()
        .with_other_transport(|key| {
            use libp2p::core::Transport as _;
            Ok(webrtc
                .upgrade(libp2p::core::upgrade::Version::V1Lazy)
                .authenticate(libp2p::noise::Config::new(key)?)
                .multiplex(libp2p::yamux::Config::default()))
        })
        .unwrap()
        .with_relay_client(libp2p::noise::Config::new, libp2p::yamux::Config::default)
        .unwrap()
        .with_behaviour(|key, relay_client| OlderBehaviour {
            relay_client,
            identify: libp2p::identify::Behaviour::new(libp2p::identify::Config::new(
                "/niketsu-identify/1".into(),
                key.public(),
            )),
            ping: libp2p::ping::Behaviour::default(),
            auth: libp2p::request_response::cbor::Behaviour::new(
                [(
                    libp2p::StreamProtocol::new(AUTH_PROTOCOL),
                    libp2p::request_response::ProtocolSupport::Outbound,
                )],
                Default::default(),
            ),
            meet: offers
                .is_some()
                .then(|| {
                    Meet::new(
                        [(
                            libp2p::StreamProtocol::new("/niketsu-webrtc/1"),
                            libp2p::request_response::ProtocolSupport::Full,
                        )],
                        Default::default(),
                    )
                })
                .into(),
        })
        .unwrap()
        .with_swarm_config(|c| c.with_idle_connection_timeout(PATIENCE))
        .build();
    let relay: Multiaddr = format!("/ip4/127.0.0.1/udp/{}/quic-v1", relay.port)
        .parse()
        .unwrap();
    swarm.dial(relay.clone()).unwrap();
    let mut asked = false;
    let opened = async {
        loop {
            match swarm.select_next_some().await {
                SwarmEvent::Behaviour(OlderBehaviourEvent::Identify(
                    libp2p::identify::Event::Received { peer_id, .. },
                )) if !asked => {
                    asked = true;
                    let request = AuthRequest {
                        room: "e2e".into(),
                        password: sha256::digest("secret"),
                    };
                    swarm.behaviour_mut().auth.send_request(&peer_id, request);
                }
                SwarmEvent::Behaviour(OlderBehaviourEvent::Auth(
                    libp2p::request_response::Event::Message { peer, .. },
                )) => {
                    let circuit = relay.clone().with(Protocol::P2p(peer));
                    swarm.listen_on(circuit.with(Protocol::P2pCircuit)).unwrap();
                }
                // the reservation is there
                SwarmEvent::NewListenAddr { .. } => return,
                _ => {}
            }
        }
    };
    tokio::time::timeout(PATIENCE, opened)
        .await
        .expect("the fake host never opened its room");
    let (answered, mut answers) = unbounded_channel();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                event = swarm.select_next_some() => {
                    let SwarmEvent::Behaviour(OlderBehaviourEvent::Meet(
                        libp2p::request_response::Event::Message {
                            message: libp2p::request_response::Message::Request {
                                request, channel, ..
                            },
                            ..
                        },
                    )) = event else {
                        continue;
                    };
                    if let Some(offers) = &offers {
                        offers.fetch_add(1, Ordering::Relaxed);
                    }
                    let (control, answered) = (control.clone(), answered.clone());
                    tokio::spawn(async move {
                        let answer = control.answer(&request.msg).await;
                        let answer = answer.map(|a| mislead(&a)).map_err(|e| e.to_string());
                        answered.send((channel, answer)).ok();
                    });
                }
                Some((channel, answer)) = answers.recv() => {
                    let meet = swarm.behaviour_mut().meet.as_mut().unwrap();
                    meet.send_response(channel, answer).ok();
                }
            }
        }
    })
}

impl Drop for OlderHost {
    fn drop(&mut self) {
        self.0.abort();
    }
}

// ------------------------------------------------------------------
// NAT: what a router does to the port of a peer behind it.
// ------------------------------------------------------------------

/// Stands between one peer and the relay, which sees the peer at a port the
/// peer does not listen on. Only the relay gets through to the peer.
pub struct Nat {
    /// The relay, as the peer behind the NAT reaches it.
    pub relay: Relay,
    knocked: Arc<AtomicBool>,
}

impl Nat {
    pub async fn before(relay: &Relay) -> Self {
        let circuits = relay.circuits.clone();
        let bind = || tokio::net::UdpSocket::bind("127.0.0.1:0");
        let (inside, outside) = (bind().await.unwrap(), bind().await.unwrap());
        let relay = SocketAddr::from(([127, 0, 0, 1], relay.port));
        let port = inside.local_addr().unwrap().port();
        let knocked = Arc::new(AtomicBool::new(false));
        let knock = knocked.clone();
        let task = tokio::spawn(async move {
            let (mut sent, mut received) = (vec![0; 65_536], vec![0; 65_536]);
            let mut peer = None;
            loop {
                tokio::select! {
                    Ok((len, from)) = inside.recv_from(&mut sent) => {
                        peer = Some(from);
                        outside.send_to(&sent[..len], relay).await.ok();
                    }
                    Ok((len, from)) = outside.recv_from(&mut received) => match peer {
                        Some(peer) if from == relay => {
                            inside.send_to(&received[..len], peer).await.ok();
                        }
                        _ => knock.store(true, Ordering::Relaxed),
                    },
                }
            }
        });
        Self {
            relay: Relay {
                port,
                task,
                circuits,
            },
            knocked,
        }
    }

    /// Whether anyone but the relay sent something to the port the NAT
    /// opened for the peer, as a hole punch does.
    pub fn knocked(&self) -> bool {
        self.knocked.load(Ordering::Relaxed)
    }
}

// ------------------------------------------------------------------
// Fake player: stands in for mpv. The test reads its state and plays the
// person at the keyboard through the handle.
// ------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PlayerState {
    /// The video the player holds: the file its peer has under that name,
    /// or the URL it plays.
    pub video: Option<Video>,
    pub position: Duration,
    pub paused: bool,
    /// What the core told the player to play the video from.
    pub source: Option<Source>,
    speed: f64,
}

#[derive(Debug, Clone)]
pub struct PlayerHandle {
    state: Arc<Mutex<PlayerState>>,
    events: UnboundedSender<MediaPlayerEvent>,
}

impl PlayerHandle {
    pub fn state(&self) -> PlayerState {
        self.state.lock().unwrap().clone()
    }

    /// The person pauses in the player window.
    pub fn pause(&self) {
        self.state.lock().unwrap().paused = true;
        self.events.send(PlayerPause.into()).unwrap();
    }

    /// The person starts playback in the player window.
    pub fn start(&self) {
        self.state.lock().unwrap().paused = false;
        self.events.send(PlayerStart.into()).unwrap();
    }

    /// The player ends up at `position` on its own, as a player that plays
    /// does, without telling the core.
    pub fn drift(&self, position: Duration) {
        self.state.lock().unwrap().position = position;
    }

    /// The person seeks in the player window.
    pub fn seek(&self, position: Duration) {
        self.state.lock().unwrap().position = position;
        self.events
            .send(PlayerPositionChange::new(position).into())
            .unwrap();
    }

    /// The player can not read on what it plays. Like mpv, it holds
    /// nothing from then on and reports that it failed.
    fn fail(&self) {
        let mut state = self.state.lock().unwrap();
        state.video = None;
        state.source = None;
        self.events.send(PlayerFailed.into()).unwrap();
    }
}

#[derive(Debug)]
struct FakePlayer {
    state: Arc<Mutex<PlayerState>>,
    events: UnboundedReceiver<MediaPlayerEvent>,
    /// Where the player itself reports that it has loaded a video.
    reports: UnboundedSender<MediaPlayerEvent>,
}

impl FakePlayer {
    fn new() -> (Self, PlayerHandle) {
        let state = Arc::new(Mutex::new(PlayerState {
            video: None,
            position: Duration::ZERO,
            paused: true,
            source: None,
            speed: 1.0,
        }));
        let (sender, events) = unbounded_channel();
        let handle = PlayerHandle {
            state: state.clone(),
            events: sender.clone(),
        };
        let reports = sender;
        let player = Self {
            state,
            events,
            reports,
        };
        (player, handle)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PlayerState> {
        self.state.lock().unwrap()
    }
}

#[async_trait]
impl MediaPlayerTrait for FakePlayer {
    fn start(&mut self) {
        self.lock().paused = false;
    }

    fn pause(&mut self) {
        self.lock().paused = true;
    }

    fn is_paused(&self) -> Option<bool> {
        let state = self.lock();
        state.video.as_ref().map(|_| state.paused)
    }

    fn set_speed(&mut self, speed: f64) {
        self.lock().speed = speed;
    }

    fn set_position(&mut self, pos: Duration) {
        self.lock().position = pos;
    }

    fn get_position(&mut self) -> Option<Duration> {
        let state = self.lock();
        state.video.as_ref().map(|_| state.position)
    }

    /// Like mpv, the player loads paused and reports when it has loaded.
    fn load(&mut self, source: Source, pos: Duration) {
        let video = match &source {
            Source::File(Location::Path(path)) => {
                Video::from(path.file_name().unwrap().to_str().unwrap())
            }
            Source::File(Location::Uri(uri)) => panic!("no peer has a file at {uri}"),
            Source::Url(url) => Video::from(url.as_str()),
            Source::Stream { file, .. } => Video::from(file.name.as_str()),
        };
        let mut state = self.lock();
        state.video = Some(video);
        state.source = Some(source);
        state.position = pos;
        state.paused = true;
        self.reports.send(PlayerLoaded.into()).ok();
    }

    fn unload(&mut self) {
        let mut state = self.lock();
        state.video = None;
        state.source = None;
    }

    async fn event(&mut self) -> MediaPlayerEvent {
        match self.events.recv().await {
            Some(event) => event,
            None => std::future::pending().await,
        }
    }
}

// ------------------------------------------------------------------
// The UI end of a core: what its user is shown, and what the test
// clicks.
// ------------------------------------------------------------------

/// What of the [`UiState`] the suite looks at.
#[derive(Debug, Clone)]
pub struct Shown {
    pub playlist: Playlist,
    pub playing_video: Option<Video>,
    /// The room the user is shown, and whether they host it.
    pub room: RoomStatus,
    pub video_share: bool,
    pub users: UserList,
    /// The lines of the chat, oldest first.
    pub messages: Vec<String>,
}

impl From<&UiState> for Shown {
    fn from(ui: &UiState) -> Self {
        Self {
            playlist: Playlist::clone(&ui.playlist),
            playing_video: ui.playing_video.clone(),
            room: ui.room_status.clone(),
            video_share: ui.video_share,
            users: UserList::clone(&ui.user_list),
            messages: ui
                .messages
                .iter()
                .map(|line| line.message.clone())
                .collect(),
        }
    }
}

impl Shown {
    /// Whether the user hosts the room they are shown; `None` while they
    /// are shown none.
    pub fn hosts(&self) -> Option<bool> {
        match self.room {
            RoomStatus::NotInRoom | RoomStatus::Joining { .. } => None,
            RoomStatus::InRoom { hosting, .. } => Some(hosting),
        }
    }

    /// The names of the users shown as the room's host.
    pub fn host_names(&self) -> Vec<String> {
        let hosts = self.users.iter().filter(|u| u.hosts);
        hosts.map(|u| u.name.to_string()).collect()
    }

    /// The names in the user list, sorted.
    pub fn user_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.users.iter().map(|u| u.name.to_string()).collect();
        names.sort();
        names
    }

    /// The names of the users shown offering the selected video, sorted.
    pub fn offering(&self) -> Vec<String> {
        let offers = |u: &&UserStatus| {
            let offered = u.offers.as_ref().map(|f| f.name.as_str());
            offered.is_some() && offered == self.playing_video.as_ref().map(|v| v.as_str())
        };
        let mut names: Vec<_> = self
            .users
            .iter()
            .filter(offers)
            .map(|u| u.name.to_string())
            .collect();
        names.sort();
        names
    }
}

#[derive(Debug, Clone)]
pub struct UiHandle(UiModel);

impl UiHandle {
    pub fn state(&self) -> Shown {
        Shown::from(&*self.0.state.borrow())
    }

    /// The person does something in the UI.
    pub fn act(&self, event: impl Into<UserInterfaceEvent>) {
        self.0.events.send(event.into()).unwrap();
    }

    /// The person sends a chat line.
    pub fn say(&self, message: &str) {
        self.0.send_message(message.to_string());
    }
}

// ------------------------------------------------------------------
// No storage: nothing is saved, and nothing was.
// ------------------------------------------------------------------

#[derive(Debug)]
struct NoStorage;

impl Storage for NoStorage {
    fn save_config(&self, _config: &Config) -> anyhow::Result<()> {
        Ok(())
    }

    fn save_playlist(&self, _room: &RoomName, _playlist: &PlaylistHandler) {}

    fn latest_playlist(&self, _room: &RoomName) -> Option<PlaylistHandler> {
        None
    }

    fn playlists(&self) -> BoxFuture<'static, PlaylistBrowser> {
        Box::pin(std::future::ready(PlaylistBrowser::default()))
    }
}

// ------------------------------------------------------------------
// Fake file database: every peer has its files, nothing is scanned.
// ------------------------------------------------------------------

#[derive(Debug)]
struct FakeDatabase {
    entries: Vec<FileEntry>,
    store: FileStore,
}

impl FakeDatabase {
    fn new(entries: Vec<FileEntry>) -> Self {
        let store = FileStore::from_iter(entries.clone());
        Self { entries, store }
    }
}

#[async_trait]
impl FileDatabaseTrait for FakeDatabase {
    fn change_folders(&mut self, _folders: Vec<String>) {}
    fn start_update(&mut self) {}
    fn stop_update(&mut self) {}

    fn find_file(&self, filename: &str) -> Option<FileEntry> {
        self.entries
            .iter()
            .find(|e| e.file_name() == filename)
            .cloned()
    }

    fn all_files(&self) -> &FileStore {
        &self.store
    }

    fn open(&self, file: &FileEntry) -> OpeningFile {
        match file.location().clone() {
            Location::Path(path) => open_path(path),
            Location::Uri(uri) => panic!("no scenario has a file at {uri}"),
        }
    }

    async fn event(&mut self) -> Option<FileDatabaseEvent> {
        std::future::pending().await
    }
}

// ------------------------------------------------------------------
// Peer: one running core and the handles of the person using it. The
// video provider is the real one, and the stream a player is given is
// read with the real reader, both wired to the communicator like in the
// client binary.
// ------------------------------------------------------------------

/// Files known by name only; nothing is on disk.
pub fn by_name(files: &[&str]) -> Vec<FileEntry> {
    files
        .iter()
        .map(|name| FileEntry::new(name.to_string(), PathBuf::from(format!("/{name}")), None))
        .collect()
}

pub struct Peer {
    pub player: PlayerHandle,
    pub ui: UiHandle,
    name: String,
    /// Its peer id, as the communicator logs it.
    id: String,
    /// Where a player of this peer gets the chunks of a stream from.
    fetch: FetchRoute,
    core: JoinHandle<()>,
}

impl Peer {
    /// Starts a core that connects to the scenario's room through `relay`.
    /// The first to arrive becomes the host, see [`Peer::hosting`]. The
    /// peer knows `files` by name only; nothing is on disk.
    pub fn join(relay: &Relay, name: &str, files: &[&str]) -> Self {
        Self::join_with_files(relay, name, by_name(files))
    }

    /// Like [`Peer::join`], for a peer whose files exist on disk.
    pub fn join_with_files(relay: &Relay, name: &str, files: Vec<FileEntry>) -> Self {
        Self::start(relay, name, files, "secret", false)
    }

    /// Like [`Peer::join`], for a peer that knows the room by `password`.
    pub fn join_with_password(relay: &Relay, name: &str, password: &str) -> Self {
        Self::start(relay, name, vec![], password, false)
    }

    /// Like [`Peer::join`], for a peer in a browser's place: it listens
    /// nowhere, punches no holes, and meets others over WebRTC.
    pub fn browser(relay: &Relay, name: &str, files: Vec<FileEntry>) -> Self {
        Self::start(relay, name, files, "secret", true)
    }

    fn start(
        relay: &Relay,
        name: &str,
        files: Vec<FileEntry>,
        password: &str,
        browser: bool,
    ) -> Self {
        let fetch = FetchRoute::default();
        let provide = ChunkRoute::default();
        let mut communicator = P2PCommunicator::new(fetch.clone(), provide.clone()).without_mdns();
        if browser {
            communicator = communicator.as_browser();
        }
        let id = communicator.peer().to_string();
        let (player, player_handle) = FakePlayer::new();
        let config = Config {
            username: ArcStr::from(name),
            relay: "127.0.0.1".to_string(),
            port: relay.port,
            room: ArcStr::from("e2e"),
            password: password.to_string(),
            auto_connect: true,
            ..Default::default()
        };
        let (core, ui) = CoreBuilder::builder()
            .communicator(Box::new(communicator))
            .player(Box::new(player))
            .file_database(Box::new(FakeDatabase::new(files)))
            .video_provider(Box::new(VideoProvider::new(provide)))
            .config(config)
            .storage(Box::new(NoStorage))
            .build();
        Self {
            player: player_handle,
            ui: UiHandle(ui),
            name: name.to_string(),
            id,
            fetch,
            core: tokio::spawn(core.run()),
        }
    }

    /// Reads the stream the player was given from its start to its end,
    /// the way mpv does: on a thread of its own, chunk by chunk. A stream
    /// whose chunks do not come fails, which the player reports.
    pub async fn read_stream(&self) -> Result<Vec<u8>, ReadError> {
        let Some(Source::Stream { provider, file }) = self.player.state().source else {
            panic!("the player of {} was given no stream", self.name);
        };
        let cancel = Arc::new(Cancel::default());
        let mut reader = Reader::of(&file, provider, self.fetch.clone(), cancel);
        let reading = tokio::task::spawn_blocking(move || {
            let mut read = Vec::new();
            let mut buf = vec![0; 100_000];
            loop {
                match reader.read(&mut buf)? {
                    0 => return Ok(read),
                    len => read.extend_from_slice(&buf[..len]),
                }
            }
        });
        let read = tokio::time::timeout(PATIENCE, reading)
            .await
            .expect("the read of the stream never returned")
            .unwrap();
        if read == Err(ReadError::Failed) {
            self.player.fail();
        }
        read
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Waits until the relay has made this peer the host, which it does for
    /// the first peer to arrive.
    pub async fn hosting(self) -> Self {
        eventually(&format!("{} hosts the room", self.name), || {
            self.ui.state().hosts() == Some(true)
        })
        .await;
        self
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.core.abort();
    }
}
