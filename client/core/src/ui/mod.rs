use std::ops::{Deref, RangeBounds};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arcstr::ArcStr;
use async_trait::async_trait;
use chrono::{DateTime, Local};
use enum_dispatch::enum_dispatch;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver as MpscReceiver, UnboundedSender as MpscSender};
use tokio::time::Instant;
use tracing::{Level, debug, trace};

use super::communicator::Intent;
use super::player::Source;
use super::playlist::Video;
use super::user::UserStatus;
use super::{CoreModel, EventHandler};
use crate::config::Config;
use crate::file_database::FileStore;
use crate::playlist::Playlist;
use crate::room::{HistorySteps, RoomName, UserList};
use crate::util::{Observed, RingBuffer};

pub mod action;
pub mod folders;
pub mod present;
pub mod selection;

pub use action::{Action, Kind, Parameter, Scope};
pub use folders::{FittingFolder, FolderSearch, fitting_folders};
pub use present::{
    ChatLine, LISTED_AT_MOST, LibraryStatus, LineError, Listed, Pane, PlaylistRow, RoomStatus,
    TextField, Timespan, Tone, UserRow, can_share_video, can_stream_from_user, cut_off_note,
    help_fits, nothing_listed, port_note, recently_added, sharing_note, switch, typed_port,
    video_count,
};
pub use selection::Selection;

/// What the program is called wherever a user reads its name: in the title
/// of a window as in a sentence, and it is what they type to start it.
pub const NAME: &str = "niketsu";

/// What a front end calls the control that bundles the actions that open a
/// search, where it offers them together: the window's list of searches.
pub const SEARCHES: &str = "Search";

#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait UserInterfaceTrait: std::fmt::Debug + Send {
    fn file_database_status(&mut self, update_status: f32);
    fn file_database(&mut self, db: FileStore);
    fn playlist(&mut self, playlist: Playlist);
    fn video_change(&mut self, video: Option<Video>);
    /// Whether a change of the playlist can be undone, and one redone.
    fn playlist_steps(&mut self, steps: HistorySteps);
    fn user_list(&mut self, user_list: UserList);
    fn user_update(&mut self, user: UserChange);
    fn player_message(&mut self, msg: PlayerMessage);
    fn username_change(&mut self, username: ArcStr);
    fn abort(&mut self);
    fn video_share(&mut self, video_share: bool);
    /// Whether this user is in a room, and in which.
    fn room_status(&mut self, status: RoomStatus);
    /// The config as it is now, whenever it changed.
    fn config(&mut self, config: Config);

    async fn event(&mut self) -> UserInterfaceEvent;
}

#[enum_dispatch(EventHandler)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserInterfaceEvent {
    PlaylistChange,
    PlaylistStep,
    VideoChange,
    Join,
    RoomChange,
    UserChange,
    UserMessage,
    FileDatabaseChange,
    FileShareChange,
    SettingsChange,
    RestoreDefaults,
    FileRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistChange {
    pub playlist: Playlist,
}

impl EventHandler for PlaylistChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("playlist change message");
        model.followed.unconfirmed = true;
        model.request(Intent::Playlist(self.playlist));
    }
}

/// A step along the playlist's history, for the whole room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistStep {
    Undo,
    Redo,
}

/// Asked for only where the history has that step: a host that keeps no
/// history, one of a version before it, cannot read the intent and would
/// end the stream of whoever sent it.
impl EventHandler for PlaylistStep {
    fn handle(self, model: &mut CoreModel) {
        trace!(step = ?self, "playlist step message");
        let steps = model.history_steps();
        let (there, intent) = match self {
            PlaylistStep::Undo => (steps.undo, Intent::UndoPlaylist),
            PlaylistStep::Redo => (steps.redo, Intent::RedoPlaylist),
        };
        if !there {
            return debug!(step = ?self, "nothing in the playlist's history to step to");
        }
        model.request(intent);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoChange {
    pub video: Video,
}

impl EventHandler for VideoChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("video change message");
        model.followed.unconfirmed = true;
        model.request(Intent::Select {
            video: Some(self.video),
            position: Duration::ZERO,
        });
    }
}

/// A join form was confirmed: the user enters `room` under `username`.
/// One event for all three, so that what is kept for the next start is
/// written once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Join {
    pub username: ArcStr,
    pub room: RoomName,
    pub password: String,
}

impl EventHandler for Join {
    fn handle(self, model: &mut CoreModel) {
        trace!("join message");
        // a name other than the one the user goes by is one they chose;
        // the one the room gave them is not theirs to keep
        let chosen = self.username != model.name();
        if chosen {
            model.given_name = None;
        }
        model.commit(|config| {
            if chosen {
                config.username = self.username;
            }
            config.room = self.room;
            config.password = self.password;
        });
        model.connect();
        model.publish_status();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomChange {
    pub password: String,
    pub room: RoomName,
}

impl EventHandler for RoomChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("room change message");
        model.commit(|config| {
            config.room = self.room;
            config.password = self.password;
        });
        model.connect();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserChange {
    pub name: ArcStr,
    pub ready: bool,
}

impl EventHandler for UserChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("user change message");
        // a name other than the one the user goes by is one they chose
        if self.name != model.name() {
            model.given_name = None;
            model.commit(|config| config.username = self.name);
        }
        model.ready = self.ready;
        model.publish_status();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserMessage {
    pub message: String,
}

/// The room's host stamps the line with the name the room knows this user
/// by, and tells everyone else.
impl EventHandler for UserMessage {
    fn handle(self, model: &mut CoreModel) {
        trace!("user chat message");
        model.request(Intent::Chat(self.message));
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PlayerMessage {
    inner: Arc<PlayerMessageInner>,
}

impl std::fmt::Debug for PlayerMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl Deref for PlayerMessage {
    type Target = PlayerMessageInner;

    fn deref(&self) -> &Self::Target {
        self.inner.deref()
    }
}

impl PlayerMessage {
    /// A line for the chat, stamped with the time it is made.
    pub fn new(message: impl Into<String>, source: MessageSource, level: MessageLevel) -> Self {
        PlayerMessageInner {
            message: message.into(),
            source,
            level,
            timestamp: Local::now(),
        }
        .into()
    }

    /// Why this program cannot do what its user asked for.
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(message, MessageSource::Internal, MessageLevel::Error)
    }
}

impl From<PlayerMessageInner> for PlayerMessage {
    fn from(value: PlayerMessageInner) -> Self {
        let inner = Arc::new(value);
        Self { inner }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PlayerMessageInner {
    pub message: String,
    pub source: MessageSource,
    pub level: MessageLevel,
    pub timestamp: DateTime<Local>,
}

impl std::fmt::Debug for PlayerMessageInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerMessage")
            .field("message", &self.message)
            .field("source", &self.source)
            .field("level", &self.level)
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageSource {
    UserMessage(ArcStr),
    UserAction(ArcStr),
    /// What the room tells this user, in no user's name.
    Room,
    /// What this program tells its user.
    Internal,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MessageLevel {
    Normal,
    Success,
    Warn,
    Error,
    Debug,
    Trace,
}

impl From<Level> for MessageLevel {
    fn from(value: Level) -> Self {
        match value {
            Level::ERROR => MessageLevel::Error,
            Level::WARN => MessageLevel::Warn,
            Level::INFO => MessageLevel::Success,
            Level::DEBUG => MessageLevel::Debug,
            Level::TRACE => MessageLevel::Trace,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDatabaseChange {
    ChangePaths(Vec<PathBuf>),
    StartUpdate,
    StopUpdate,
}

impl EventHandler for FileDatabaseChange {
    fn handle(self, model: &mut CoreModel) {
        match self {
            FileDatabaseChange::ChangePaths(paths) => {
                trace!("filedatabase change paths message");
                model.commit(|config| {
                    let folder = |path: &PathBuf| path.to_string_lossy().into_owned();
                    config.media_dirs = paths.iter().map(folder).collect();
                });
                model.database.change_paths(paths);
            }
            FileDatabaseChange::StartUpdate => {
                trace!("filedatabase start update message");
                model.database.start_update()
            }

            FileDatabaseChange::StopUpdate => {
                trace!("filedatabase stop update message");
                model.database.stop_update()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileShareChange {
    // pub video_share: bool,
}

impl EventHandler for FileShareChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("video share change message");
        if model.video_provider.sharing() {
            return model.stop_sharing();
        }

        let Some(current_video) = model.state.video.clone() else {
            model.ui.player_message(PlayerMessage::error(
                "No video is playing, so there is nothing to share.",
            ));
            return;
        };

        let Some(file) = model.database.find_file(current_video.as_str()) else {
            model.ui.player_message(PlayerMessage::error(
                "This video is not in your library, so you cannot share it.",
            ));
            return;
        };

        model.video_provider.start_providing(file);
        model.ui.video_share(true);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRequest {}

impl EventHandler for FileRequest {
    fn handle(self, model: &mut CoreModel) {
        trace!("video file request message");
        let Some(current_video) = model.state.video.clone() else {
            model.ui.player_message(PlayerMessage::error(
                "No video is playing, so there is nothing to stream.",
            ));
            return;
        };

        if model.database.find_file(current_video.as_str()).is_some() {
            model.ui.player_message(PlayerMessage::error(
                "This video is in your library and plays from there.",
            ));
            return;
        };

        // A random provider per request, so a retry after a failure is not
        // stuck with the same (possibly unreachable) peer. A v4 uuid is a
        // random number.
        let random = uuid::Uuid::new_v4().as_u128() as usize;
        let mut providers = model.providers_of(&current_video);
        if providers.is_empty() {
            model.ui.player_message(PlayerMessage::error(
                "Nobody in the room shares this video.",
            ));
            return;
        }
        let (provider, file) = providers.swap_remove(random % providers.len());
        let source = Source::Stream { provider, file };
        model.play(Some(source), Instant::now());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsChange {
    pub relay: String,
    pub port: u16,
    pub auto_connect: bool,
    pub auto_share: bool,
}

impl EventHandler for SettingsChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("settings change message");
        model.change_settings(|config| {
            config.relay = self.relay;
            config.port = self.port;
            config.auto_connect = self.auto_connect;
            config.auto_share = self.auto_share;
        });
    }
}

/// [`Action::RestoreDefaults`]: the settings go back to what niketsu starts
/// with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreDefaults;

impl EventHandler for RestoreDefaults {
    fn handle(self, model: &mut CoreModel) {
        trace!("restore defaults message");
        model.change_settings(Config::restore_defaults);
    }
}

impl CoreModel {
    /// Changes the settings and saves them. The room is joined again
    /// where it is reached another way now, by a core that had joined one.
    fn change_settings(&mut self, change: impl FnOnce(&mut Config)) {
        let reached_at = |config: &Config| (config.relay.clone(), config.port);
        let before = reached_at(&self.config);
        self.commit(change);
        if reached_at(&self.config) != before && self.communicator.has_endpoint() {
            self.connect();
        }
    }
}

#[derive(Debug)]
pub struct UserInterface {
    model: UiModel,
    ui_events: MpscReceiver<UserInterfaceEvent>,
}

impl UserInterface {
    pub fn new(config: &Config) -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let notify = Arc::new(Notify::new());
        let user = UserStatus {
            name: config.username.clone(),
            ..Default::default()
        };
        let model = UiModel {
            file_database: Observed::<_>::default_with_notify(&notify),
            file_database_status: Observed::<_>::default_with_notify(&notify),
            playlist: Observed::<_>::default_with_notify(&notify),
            playlist_steps: Observed::<_>::default_with_notify(&notify),
            playing_video: Observed::<_>::default_with_notify(&notify),
            user_list: Observed::<_>::default_with_notify(&notify),
            user: Observed::<_>::new(user, &notify),
            video_share: Observed::new(false, &notify),
            room_status: Observed::<_>::default_with_notify(&notify),
            config: Observed::new(config.clone(), &notify),
            messages: Observed::new(RingBuffer::new(1000), &notify),
            events: tx,
            running: Observed::new(true, &notify),
            notify,
        };
        Self {
            model,
            ui_events: rx,
        }
    }

    pub fn model(&self) -> &UiModel {
        &self.model
    }
}

#[async_trait]
impl UserInterfaceTrait for UserInterface {
    fn file_database_status(&mut self, update_status: f32) {
        self.model.file_database_status.set(update_status);
    }

    fn file_database(&mut self, db: FileStore) {
        self.model.file_database.set(db);
    }

    fn playlist(&mut self, playlist: Playlist) {
        self.model.playlist.set(playlist);
    }

    fn video_change(&mut self, video: Option<Video>) {
        self.model.playing_video.set(video);
    }

    fn playlist_steps(&mut self, steps: HistorySteps) {
        self.model.playlist_steps.set(steps);
    }

    fn user_list(&mut self, room_list: UserList) {
        self.model.user_list.set(room_list);
    }

    fn user_update(&mut self, user: UserChange) {
        self.model.user.set(user.into());
    }

    fn player_message(&mut self, msg: PlayerMessage) {
        self.model.messages.rcu(|msgs| {
            let mut msgs = RingBuffer::clone(msgs);
            msgs.push(msg.clone());
            msgs
        });
    }

    fn username_change(&mut self, username: ArcStr) {
        let mut user = self.model.user.get_inner();
        user.name = username;
        self.model.user.set(user)
    }

    fn abort(&mut self) {
        self.model.running.set(false);
    }

    fn video_share(&mut self, video_share: bool) {
        self.model.video_share.set(video_share)
    }

    fn room_status(&mut self, status: RoomStatus) {
        self.model.room_status.set(status)
    }

    fn config(&mut self, config: Config) {
        self.model.config.set(config)
    }

    async fn event(&mut self) -> UserInterfaceEvent {
        self.ui_events.recv().await.expect("ui event stream ended")
    }
}

#[derive(Clone, Debug)]
pub struct UiModel {
    pub file_database: Observed<FileStore>,
    pub file_database_status: Observed<f32>,
    pub playlist: Observed<Playlist>,
    /// Whether a change of the playlist can be undone, and one redone.
    pub playlist_steps: Observed<HistorySteps>,
    pub playing_video: Observed<Option<Video>>,
    pub user_list: Observed<UserList>,
    pub user: Observed<UserStatus>,
    pub messages: Observed<RingBuffer<PlayerMessage>>,
    pub video_share: Observed<bool>,
    pub room_status: Observed<RoomStatus>,
    /// The config as core has it and has saved it. A form fills from it;
    /// nothing but core changes or writes it.
    pub config: Observed<Config>,
    pub events: MpscSender<UserInterfaceEvent>,
    pub running: Observed<bool>,
    pub notify: Arc<Notify>,
}

impl UiModel {
    /// Adds `videos` to the playlist below the video at `after`, which is
    /// the one the user has selected, and at the end when they have
    /// selected none.
    pub fn add_videos(&self, videos: Vec<Video>, after: Option<usize>) {
        trace!(?after, "add videos");
        self.edit_playlist(|playlist| playlist.add_after(videos, after));
    }

    /// Takes the videos at `range` off the playlist.
    pub fn remove_videos(&self, range: impl RangeBounds<usize>) {
        trace!("remove videos");
        self.edit_playlist(|playlist| drop(playlist.remove_at(range)));
    }

    /// Moves the videos at `range` in front of the video that is at `to`
    /// now, and to the end when `to` is the length of the playlist.
    pub fn move_videos(&self, range: impl RangeBounds<usize>, to: usize) {
        trace!(to, "move videos");
        self.edit_playlist(|playlist| playlist.move_to(range, to));
    }

    /// Takes each of `videos` off the playlist, wherever it is: for videos
    /// that need not lie together, like the ones a search found.
    pub fn remove_each(&self, videos: &[Video]) {
        trace!("remove each video");
        self.edit_playlist(|playlist| playlist.remove_each(videos));
    }

    /// Puts `videos` below the video at `after`, and at the end when the
    /// user has selected none. Unlike [`add_videos`](Self::add_videos) it
    /// moves a video the playlist holds already: for what the user copied
    /// or found in the playlist and wants in another place.
    pub fn place_videos(&self, videos: Vec<Video>, after: Option<usize>) {
        trace!(?after, "place videos");
        self.edit_playlist(|playlist| playlist.place_after(videos, after));
    }

    /// Turns the order of the videos at `range` around.
    pub fn reverse_videos(&self, range: impl RangeBounds<usize>) {
        trace!("reverse videos");
        self.edit_playlist(|playlist| playlist.reverse_at(range));
    }

    /// Plays `video` for the room.
    pub fn play(&self, video: Video) {
        trace!("play video");
        self.playing_video.set(Some(video.clone()));
        self.send(VideoChange { video });
    }

    /// Sets the room's playlist back to how it was before its last change.
    /// The playlist shows it once the room has done so.
    pub fn undo_playlist_change(&self) {
        trace!("undo playlist change");
        self.send(PlaylistStep::Undo);
    }

    /// Makes the change of the room's playlist that was undone again.
    pub fn redo_playlist_change(&self) {
        trace!("redo playlist change");
        self.send(PlaylistStep::Redo);
    }

    /// Sets the settings back to what niketsu starts with.
    pub fn restore_defaults(&self) {
        trace!("restore defaults");
        self.send(RestoreDefaults);
    }

    /// The one place the user's edit of the playlist is shown before the
    /// room has taken it. An edit that changes nothing is not asked for.
    fn edit_playlist(&self, edit: impl FnOnce(&mut Playlist)) {
        let shown = self.playlist.get_inner_arc();
        let mut playlist = Playlist::clone(&shown);
        edit(&mut playlist);
        if playlist == *shown {
            return;
        }
        self.playlist.set(playlist.clone());
        self.send(PlaylistChange { playlist });
    }

    fn send(&self, event: impl Into<UserInterfaceEvent>) {
        let res = self.events.send(event.into()).map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn user_ready_toggle(&self) {
        trace!("toggle user ready");
        let mut user = self.user.get_inner();
        user.ready = !user.ready;
        self.user.set(user.clone());
        let res = self
            .events
            .send(UserInterfaceEvent::UserChange(UserChange {
                name: user.name.clone(),
                ready: user.ready,
            }))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn send_message(&self, msg: String) {
        trace!("send user message");
        let player_message = PlayerMessage::new(
            msg.clone(),
            MessageSource::UserMessage(self.user.get_inner_arc().name.clone()),
            MessageLevel::Normal,
        );
        self.messages.rcu(|msgs| {
            let mut msgs = RingBuffer::clone(msgs);
            msgs.push(player_message.clone());
            msgs
        });
        let res = self
            .events
            .send(UserInterfaceEvent::UserMessage(UserMessage {
                message: msg,
            }))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    /// Tells this user in the chat why a line they typed was not done.
    /// Nobody else hears of it.
    pub fn report(&self, error: LineError) {
        trace!(?error, "line not done");
        let message = PlayerMessage::error(error.sentence());
        self.messages.rcu(|msgs| {
            let mut msgs = RingBuffer::clone(msgs);
            msgs.push(message.clone());
            msgs
        });
    }

    pub fn change_db_paths(&self, paths: Vec<PathBuf>) {
        trace!("change db paths");
        let res = self
            .events
            .send(UserInterfaceEvent::FileDatabaseChange(
                FileDatabaseChange::ChangePaths(paths),
            ))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn start_db_update(&self) {
        trace!("start db update");
        let res = self
            .events
            .send(UserInterfaceEvent::FileDatabaseChange(
                FileDatabaseChange::StartUpdate,
            ))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn stop_db_update(&self) {
        trace!("stop db update");
        let res = self
            .events
            .send(UserInterfaceEvent::FileDatabaseChange(
                FileDatabaseChange::StopUpdate,
            ))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    /// Joins `room` under `username`: what a join form asks for when it is
    /// confirmed. The user is shown under the name at once.
    pub fn join_room(&self, username: ArcStr, room: RoomName, password: String) {
        trace!("join room");
        let mut user = self.user.get_inner();
        user.name = username.clone();
        self.user.set(user);
        self.send(Join {
            username,
            room,
            password,
        });
    }

    pub fn change_room(&self, request: RoomChange) {
        trace!("change room");
        let res = self
            .events
            .send(UserInterfaceEvent::RoomChange(request))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn video_share_toggle(&self) {
        trace!("toggle video sharing");
        let res = self
            .events
            .send(UserInterfaceEvent::FileShareChange(FileShareChange {
                // video_share,
            }))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn change_settings(&self, request: SettingsChange) {
        trace!("reconnecting");
        let res = self
            .events
            .send(UserInterfaceEvent::SettingsChange(request))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    pub fn video_file_request(&self) {
        trace!("send video file request");
        let res = self
            .events
            .send(UserInterfaceEvent::FileRequest(FileRequest {}))
            .map_err(anyhow::Error::from);
        crate::log_err!(res)
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::cell::RefCell;

    use mockall::predicate::eq;
    use multiaddr::{Multiaddr, Protocol};

    use super::*;
    use crate::builder::CoreBuilder;
    use crate::communicator::{EndpointInfo, MockCommunicatorTrait, OutgoingMessage};
    use crate::file_database::MockFileDatabaseTrait;
    use crate::player::MockMediaPlayerTrait;
    use crate::room::Role;
    use crate::user::User;
    use crate::{ConfigSaver, Core, MockVideoProviderTrait};

    // The PlaylistChange and VideoChange handlers are covered by the dance
    // suite (tests/dance), which asserts the converged room state instead
    // of pinning the handlers' call sequences on mocks.

    thread_local! {
        /// What the core of this test saved, oldest first.
        static SAVED: RefCell<Vec<Config>> = const { RefCell::new(Vec::new()) };
    }

    /// Where a test's core saves its config: nowhere but here.
    fn record(config: &Config) -> anyhow::Result<()> {
        SAVED.with_borrow_mut(|saved| saved.push(config.clone()));
        Ok(())
    }

    fn refuse(_: &Config) -> anyhow::Result<()> {
        anyhow::bail!("disk full")
    }

    fn saved() -> Vec<Config> {
        SAVED.take()
    }

    struct Mocks {
        communicator: MockCommunicatorTrait,
        ui: MockUserInterfaceTrait,
        file_database: MockFileDatabaseTrait,
        video_provider: MockVideoProviderTrait,
        save_config: ConfigSaver,
    }

    impl Default for Mocks {
        fn default() -> Self {
            Self {
                communicator: MockCommunicatorTrait::with_peer(),
                ui: MockUserInterfaceTrait::default(),
                file_database: MockFileDatabaseTrait::default(),
                video_provider: MockVideoProviderTrait::default(),
                save_config: record,
            }
        }
    }

    impl Mocks {
        /// A UI that is shown `config`, once, and nothing else.
        fn shown(config: &Config) -> Self {
            let mut mocks = Self::default();
            mocks
                .ui
                .expect_config()
                .once()
                .with(eq(config.clone()))
                .return_const(());
            mocks
        }

        fn core(self, config: Config) -> Core {
            CoreBuilder::builder()
                .communicator(Box::new(self.communicator))
                .player(Box::new(MockMediaPlayerTrait::default()))
                .ui(Box::new(self.ui))
                .file_database(Box::new(self.file_database))
                .video_provider(Box::new(self.video_provider))
                .config(config)
                .saved_playlist(|_| None)
                .save_playlist(|_, _| {})
                .save_config(self.save_config)
                .build()
        }
    }

    fn model(config: &Config) -> (UiModel, MpscReceiver<UserInterfaceEvent>) {
        let ui = UserInterface::new(config);
        (ui.model, ui.ui_events)
    }

    fn videos<const N: usize>(names: [&str; N]) -> Vec<Video> {
        names.into_iter().map(Video::from).collect()
    }

    #[test]
    fn a_line_that_was_not_done_is_an_error_of_the_chat_and_asks_for_nothing() {
        let (model, mut events) = model(&Config::default());
        model.report(LineError::NoAction("rescan".to_string()));
        let messages = model.messages.get_inner_arc();
        let last = messages.get(messages.len() - 1).expect("a line");
        assert_eq!(last.message, "There is no action called \"rescan\".");
        assert_eq!(last.level, MessageLevel::Error);
        assert_eq!(last.source, MessageSource::Internal);
        assert!(events.try_recv().is_err(), "nobody else hears of it");
    }

    #[test]
    fn joining_a_room_saves_the_room_and_its_password() {
        let addr: Cow<_> = "duckduckgo.com".into();
        let multi_addr = Multiaddr::empty()
            .with(Protocol::Dns(addr.clone()))
            .with(Protocol::Udp(7766))
            .with(Protocol::QuicV1);
        let password = String::from("passwd");
        let room = arcstr::literal!("room1");
        let config = Config {
            username: arcstr::literal!("max"),
            relay: addr.to_string(),
            ..Default::default()
        };
        let joined = Config {
            room: room.clone(),
            password: password.clone(),
            ..config.clone()
        };
        let endpoint = EndpointInfo {
            addr: multi_addr,
            password: password.clone(),
            room: room.clone(),
        };

        let mut mocks = Mocks::shown(&joined);
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(endpoint))
            .return_const(());
        let mut core = mocks.core(config);

        RoomChange { password, room }.handle(&mut core.model);

        assert_eq!(core.model.config, joined);
        assert_eq!(saved(), [joined]);
    }

    #[test]
    fn a_join_under_a_new_name_is_saved_once_and_told_to_the_room() {
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let joined = Config {
            username: arcstr::literal!("moritz"),
            room: arcstr::literal!("room1"),
            password: String::from("passwd"),
            ..config.clone()
        };
        let status = OutgoingMessage::from(Intent::Status(User {
            name: joined.username.clone(),
            ..Default::default()
        }));

        // shown once, saved once: the name, the room and the password
        let mut mocks = Mocks::shown(&joined);
        mocks.video_provider.expect_offered().return_const(None);
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(joined.endpoint()))
            .return_const(());
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(status))
            .return_const(());
        let mut core = mocks.core(config);
        core.model.role = Role::follower();

        let join = Join {
            username: joined.username.clone(),
            room: joined.room.clone(),
            password: joined.password.clone(),
        };
        join.handle(&mut core.model);

        assert_eq!(core.model.config, joined);
        assert_eq!(saved(), [joined]);
    }

    #[test]
    fn a_join_under_the_name_the_room_gave_keeps_the_chosen_one() {
        let config = Config {
            username: arcstr::literal!("max"),
            room: arcstr::literal!("room1"),
            ..Default::default()
        };
        let mut mocks = Mocks::default();
        mocks.video_provider.expect_offered().return_const(None);
        mocks.communicator.expect_connect().once().return_const(());
        mocks.communicator.expect_send().once().return_const(());
        let mut core = mocks.core(config.clone());
        core.model.role = Role::follower();
        let given = arcstr::literal!("max_synergy");
        core.model.given_name = Some(given.clone());

        let join = Join {
            username: given.clone(),
            room: config.room.clone(),
            password: config.password.clone(),
        };
        join.handle(&mut core.model);

        assert_eq!(core.model.config, config);
        assert_eq!(core.model.name(), given);
        assert_eq!(saved(), []);
    }

    #[test]
    fn joining_the_same_room_again_joins_and_has_nothing_to_save() {
        let config = Config {
            room: arcstr::literal!("room1"),
            password: String::from("passwd"),
            ..Default::default()
        };
        let mut mocks = Mocks::default();
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(config.endpoint()))
            .return_const(());
        let mut core = mocks.core(config.clone());

        let change = RoomChange {
            password: config.password.clone(),
            room: config.room.clone(),
        };
        change.handle(&mut core.model);

        assert_eq!(saved(), []);
    }

    #[test]
    fn a_new_username_is_saved_and_told_to_the_room() {
        let user_new = arcstr::literal!("moritz");
        let ready = true;
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let renamed = Config {
            username: user_new.clone(),
            ..config.clone()
        };
        let message = OutgoingMessage::from(Intent::Status(User {
            ready,
            name: user_new.clone(),
            ..Default::default()
        }));

        let mut mocks = Mocks::shown(&renamed);
        mocks.video_provider.expect_offered().return_const(None);
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(message))
            .return_const(());
        let mut core = mocks.core(config);
        // a follower asks its host and touches nothing else
        core.model.role = Role::follower();
        assert!(!core.model.ready);

        let change = UserChange {
            name: user_new,
            ready,
        };
        change.handle(&mut core.model);

        assert_eq!(core.model.config, renamed);
        assert_eq!(core.model.ready, ready);
        assert_eq!(saved(), [renamed]);
    }

    #[test]
    fn getting_ready_is_told_to_the_room_and_is_nothing_to_save() {
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let mut mocks = Mocks::default();
        mocks.video_provider.expect_offered().return_const(None);
        mocks.communicator.expect_send().once().return_const(());
        let mut core = mocks.core(config.clone());
        core.model.role = Role::follower();

        let change = UserChange {
            name: config.username.clone(),
            ready: true,
        };
        change.handle(&mut core.model);

        assert!(core.model.ready);
        assert_eq!(saved(), []);
    }

    #[test]
    fn a_name_the_room_gave_is_not_saved_as_the_users_own() {
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let given = arcstr::literal!("max_synergy");
        let status = |ready| {
            OutgoingMessage::from(Intent::Status(User {
                ready,
                name: given.clone(),
                ..Default::default()
            }))
        };
        let mut mocks = Mocks::default();
        mocks.video_provider.expect_offered().return_const(None);
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(status(true)))
            .return_const(());
        let mut core = mocks.core(config.clone());
        core.model.role = Role::follower();
        core.model.given_name = Some(given.clone());

        // the UI names its user as the room does when it says they are ready
        let change = UserChange {
            name: given.clone(),
            ready: true,
        };
        change.handle(&mut core.model);

        assert_eq!(core.model.name(), given);
        assert_eq!(core.model.config, config);
        assert_eq!(saved(), []);
    }

    #[test]
    fn a_user_with_a_given_name_who_chooses_one_asks_the_room_for_it() {
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let chosen = arcstr::literal!("moritz");
        let renamed = Config {
            username: chosen.clone(),
            ..config.clone()
        };
        let message = OutgoingMessage::from(Intent::Status(User {
            name: chosen.clone(),
            ..Default::default()
        }));
        let mut mocks = Mocks::shown(&renamed);
        mocks.video_provider.expect_offered().return_const(None);
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(message))
            .return_const(());
        let mut core = mocks.core(config);
        core.model.role = Role::follower();
        core.model.given_name = Some(arcstr::literal!("max_synergy"));

        let change = UserChange {
            name: chosen.clone(),
            ready: false,
        };
        change.handle(&mut core.model);

        assert_eq!(core.model.name(), chosen);
        assert_eq!(saved(), [renamed]);
    }

    #[test]
    fn test_user_message() {
        let user_msg = String::from("hello world!");
        let config = Config {
            username: arcstr::literal!("max"),
            ..Default::default()
        };
        let message = OutgoingMessage::from(Intent::Chat(user_msg.clone()));

        let mut mocks = Mocks::default();
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(message))
            .return_const(());
        let mut core = mocks.core(config);
        // a follower's line goes to its host, which stamps it
        core.model.role = Role::follower();

        let change = UserMessage { message: user_msg };
        change.handle(&mut core.model);
    }

    #[test]
    fn test_file_database_change_start_stop() {
        let mut mocks = Mocks::default();
        mocks
            .file_database
            .expect_start_update()
            .once()
            .return_const(());
        mocks
            .file_database
            .expect_stop_update()
            .once()
            .return_const(());
        let mut core = mocks.core(Config::default());

        FileDatabaseChange::StartUpdate.handle(&mut core.model);
        FileDatabaseChange::StopUpdate.handle(&mut core.model);

        assert_eq!(saved(), []);
    }

    #[test]
    fn new_library_folders_are_saved_and_scanned() {
        let paths: Vec<PathBuf> = vec!["/videos".into(), "/music".into()];
        let paths_clone = paths.clone();
        let changed = Config {
            media_dirs: vec!["/videos".to_string(), "/music".to_string()],
            ..Default::default()
        };

        let mut mocks = Mocks::shown(&changed);
        let file_database = &mut mocks.file_database;
        // which of them are new, and so to scan, is the library's to say
        file_database
            .expect_change_paths()
            .once()
            .with(eq(paths_clone))
            .return_const(());
        let mut core = mocks.core(Config::default());

        FileDatabaseChange::ChangePaths(paths).handle(&mut core.model);

        assert_eq!(core.model.config, changed);
        assert_eq!(saved(), [changed]);
    }

    #[test]
    fn changed_switches_are_saved_and_leave_the_room_alone() {
        let changed = Config {
            auto_connect: true,
            auto_share: true,
            ..Default::default()
        };
        // the mock communicator fails the test if it is asked anything
        let mut core = Mocks::shown(&changed).core(Config::default());

        let change = SettingsChange {
            relay: changed.relay.clone(),
            port: changed.port,
            auto_connect: true,
            auto_share: true,
        };
        change.handle(&mut core.model);

        assert_eq!(core.model.config, changed);
        assert_eq!(saved(), [changed]);
    }

    #[test]
    fn a_new_relay_is_saved_and_the_room_joined_again_through_it() {
        let config = Config {
            room: arcstr::literal!("room1"),
            ..Default::default()
        };
        let changed = Config {
            relay: "example.org".to_string(),
            port: 1234,
            ..config.clone()
        };

        let mut mocks = Mocks::shown(&changed);
        mocks.communicator.expect_has_endpoint().return_const(true);
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(changed.endpoint()))
            .return_const(());
        let mut core = mocks.core(config);

        let change = SettingsChange {
            relay: changed.relay.clone(),
            port: changed.port,
            auto_connect: false,
            auto_share: false,
        };
        change.handle(&mut core.model);

        assert_eq!(saved(), [changed]);
    }

    #[test]
    fn a_new_relay_joins_nothing_for_a_user_who_joined_no_room() {
        let changed = Config {
            port: 1234,
            ..Default::default()
        };
        let mut mocks = Mocks::shown(&changed);
        mocks.communicator.expect_has_endpoint().return_const(false);
        let mut core = mocks.core(Config::default());

        let change = SettingsChange {
            relay: changed.relay.clone(),
            port: changed.port,
            auto_connect: false,
            auto_share: false,
        };
        change.handle(&mut core.model);

        assert_eq!(saved(), [changed]);
    }

    #[test]
    fn unchanged_settings_are_not_saved() {
        let config = Config::default();
        let mut core = Mocks::default().core(config.clone());

        let change = SettingsChange {
            relay: config.relay.clone(),
            port: config.port,
            auto_connect: config.auto_connect,
            auto_share: config.auto_share,
        };
        change.handle(&mut core.model);

        assert_eq!(saved(), []);
    }

    #[test]
    fn restoring_defaults_saves_them_and_joins_the_room_again() {
        let config = Config {
            username: arcstr::literal!("max"),
            media_dirs: vec!["/videos".to_string()],
            relay: "example.org".to_string(),
            port: 1234,
            room: arcstr::literal!("room1"),
            password: String::from("passwd"),
            auto_connect: true,
            auto_share: true,
            ..Default::default()
        };
        let restored = Config {
            username: config.username.clone(),
            media_dirs: config.media_dirs.clone(),
            room: config.room.clone(),
            password: config.password.clone(),
            ..Default::default()
        };

        let mut mocks = Mocks::shown(&restored);
        mocks.communicator.expect_has_endpoint().return_const(true);
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(restored.endpoint()))
            .return_const(());
        let mut core = mocks.core(config);

        RestoreDefaults.handle(&mut core.model);

        assert_eq!(core.model.config, restored);
        assert_eq!(saved(), [restored]);
    }

    #[test]
    fn restoring_defaults_that_are_set_saves_nothing() {
        let mut core = Mocks::default().core(Config::default());
        RestoreDefaults.handle(&mut core.model);
        assert_eq!(saved(), []);
    }

    #[test]
    fn a_config_that_cannot_be_saved_is_an_error_in_the_chat() {
        let changed = Config {
            auto_share: true,
            ..Default::default()
        };
        let mut mocks = Mocks::shown(&changed);
        mocks.save_config = refuse;
        mocks
            .ui
            .expect_player_message()
            .once()
            .withf(|line| {
                let chat = ChatLine::new(line, "max");
                chat.tone == Tone::Error
                    && chat.text == "Your settings could not be saved: disk full."
            })
            .return_const(());
        let mut core = mocks.core(Config::default());

        let change = SettingsChange {
            relay: changed.relay.clone(),
            port: changed.port,
            auto_connect: false,
            auto_share: true,
        };
        change.handle(&mut core.model);

        // the change holds for as long as niketsu runs
        assert_eq!(core.model.config, changed);
    }

    #[test]
    fn the_model_starts_with_the_config_and_in_no_room() {
        let config = Config {
            username: arcstr::literal!("max"),
            room: arcstr::literal!("room1"),
            ..Default::default()
        };
        let (model, _events) = model(&config);
        assert_eq!(model.config.get_inner(), config);
        assert_eq!(model.room_status.get_inner(), RoomStatus::NotInRoom);
        assert_eq!(model.user.get_inner().name, "max");
    }

    #[test]
    fn the_model_shows_the_config_and_the_room_core_tells_it() {
        let mut ui = UserInterface::new(&Config::default());
        let changed = Config {
            auto_share: true,
            ..Default::default()
        };
        let status = RoomStatus::InRoom {
            name: arcstr::literal!("room1"),
            hosting: true,
        };

        ui.config(changed.clone());
        ui.room_status(status.clone());

        assert_eq!(ui.model().config.get_inner(), changed);
        assert_eq!(ui.model().room_status.get_inner(), status);
    }

    #[test]
    fn videos_are_added_below_the_selected_one() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.add_videos(videos(["x", "y"]), Some(1));

        let playlist = Playlist::from_iter(["a", "b", "x", "y", "c"]);
        // shown before the room has taken it
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn videos_are_added_at_the_end_with_nothing_selected() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.add_videos(videos(["x", "y"]), None);

        let playlist = Playlist::from_iter(["a", "b", "c", "x", "y"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn videos_are_removed_from_the_playlist() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.remove_videos(0..=1);

        let playlist = Playlist::from_iter(["c"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn videos_are_moved_in_the_playlist() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.move_videos(0..1, 3);

        let playlist = Playlist::from_iter(["b", "c", "a"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn videos_are_removed_wherever_they_are() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.remove_each(&videos(["c", "a"]));

        let playlist = Playlist::from_iter(["b"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn videos_are_placed_below_the_selected_one_whether_new_or_not() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.place_videos(videos(["c", "x"]), Some(0));

        let playlist = Playlist::from_iter(["a", "c", "x", "b"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn a_selection_of_videos_is_turned_around() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));

        model.reverse_videos(1..=2);

        let playlist = Playlist::from_iter(["a", "c", "b"]);
        assert_eq!(model.playlist.get_inner(), playlist);
        assert_eq!(events.try_recv(), Ok(PlaylistChange { playlist }.into()));
    }

    #[test]
    fn an_edit_that_changes_nothing_asks_the_room_for_nothing() {
        let (model, mut events) = model(&Config::default());
        model.playlist.set(Playlist::from_iter(["a", "b", "c"]));
        assert!(model.playlist.changed());

        model.add_videos(videos(["a", "c"]), Some(0));
        model.add_videos(Vec::new(), None);
        model.remove_videos(5..9);
        model.move_videos(1..=1, 1);

        assert!(events.try_recv().is_err());
        assert!(!model.playlist.changed());
    }

    #[test]
    fn playing_a_video_shows_it_and_asks_the_room_for_it() {
        let (model, mut events) = model(&Config::default());
        let video = Video::from("video1");

        model.play(video.clone());

        assert_eq!(model.playing_video.get_inner(), Some(video.clone()));
        assert_eq!(events.try_recv(), Ok(VideoChange { video }.into()));
    }

    #[test]
    fn restoring_defaults_is_asked_of_core() {
        let (model, mut events) = model(&Config::default());
        model.restore_defaults();
        assert_eq!(events.try_recv(), Ok(RestoreDefaults.into()));
        // core shows the config once it has changed it
        assert!(!model.config.changed());
    }

    #[test]
    fn test_user_ready_toggle() {
        let (model, _events) = model(&Config::default());
        model.user_ready_toggle();
        assert!(model.user.get_inner().ready);
    }

    #[test]
    fn test_send_message() {
        let (model, _events) = model(&Config::default());

        model.send_message("Hello, world!".to_string());

        let messages = model.messages.get_inner();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages.get(0).unwrap().message, "Hello, world!");
    }

    #[test]
    fn test_change_db_paths() {
        let (model, mut events) = model(&Config::default());
        let paths = vec![
            PathBuf::from("/path/to/file1"),
            PathBuf::from("/path/to/file2"),
        ];

        model.change_db_paths(paths.clone());

        let event = FileDatabaseChange::ChangePaths(paths).into();
        assert_eq!(events.try_recv(), Ok(event));
    }

    #[test]
    fn test_start_db_update() {
        let (model, mut events) = model(&Config::default());
        model.start_db_update();
        let event = FileDatabaseChange::StartUpdate.into();
        assert_eq!(events.try_recv(), Ok(event));
    }

    #[test]
    fn test_stop_db_update() {
        let (model, mut events) = model(&Config::default());
        model.stop_db_update();
        let event = FileDatabaseChange::StopUpdate.into();
        assert_eq!(events.try_recv(), Ok(event));
    }

    #[test]
    fn a_join_is_one_event_and_shows_the_name_at_once() {
        let (model, mut events) = model(&Config::default());
        let name = arcstr::literal!("moritz");
        let room = arcstr::literal!("room1");

        model.join_room(name.clone(), room.clone(), String::from("passwd"));

        let join = Join {
            username: name.clone(),
            room,
            password: String::from("passwd"),
        };
        assert_eq!(events.try_recv(), Ok(join.into()));
        assert!(events.try_recv().is_err(), "nothing else is asked for");
        assert_eq!(model.user.get_inner().name, name);
    }

    #[test]
    fn test_change_room() {
        let (model, mut events) = model(&Config::default());
        let request = RoomChange {
            password: String::from("passwd"),
            room: arcstr::literal!("room1"),
        };

        model.change_room(request.clone());

        assert_eq!(events.try_recv(), Ok(request.into()));
    }
}
