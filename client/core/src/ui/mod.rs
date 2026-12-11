use std::ops::{Deref, RangeBounds};
use std::path::PathBuf;
use std::sync::Arc;

use arcstr::ArcStr;
use async_trait::async_trait;
use chrono::{DateTime, Local};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver as MpscReceiver, UnboundedSender as MpscSender};
use tracing::{Level, trace};

use super::playlist::Video;
use super::user::UserStatus;
use crate::config::Config;
use crate::file_database::FileStore;
use crate::playlist::Playlist;
use crate::room::{HistorySteps, RoomName, UserList};
use crate::util::{Observed, RingBuffer};

mod event;

pub mod action;
pub mod folders;
pub mod present;
pub mod selection;

pub use action::{Action, Kind, Parameter, Scope};
pub use event::*;
pub use folders::{
    FittingFolder, FolderSearch, above, browse_from, fitting_folders, folder_to_add, inside,
};
pub use present::{
    CUT_NAME_END, ChatLine, LISTED_AT_MOST, LibraryStatus, LineError, Listed, Pane, PlaylistRow,
    RoomStatus, TextField, Timespan, Tone, UserRow, can_share_video, can_stream_from_user,
    cut_off_note, help_fits, not_in_library_note, nothing_listed, port_note, recently_added,
    sharing_note, switch, typed_port, video_count,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserChange {
    pub name: ArcStr,
    pub ready: bool,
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
        let ready = user.ready;
        self.user.set(user);
        self.send(ReadyChange { ready });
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
        self.send(UserMessage { message: msg });
    }

    pub fn change_db_paths(&self, paths: Vec<PathBuf>) {
        trace!("change db paths");
        self.send(FileDatabaseChange::ChangePaths(paths));
    }

    pub fn start_db_update(&self) {
        trace!("start db update");
        self.send(FileDatabaseChange::StartUpdate);
    }

    pub fn stop_db_update(&self) {
        trace!("stop db update");
        self.send(FileDatabaseChange::StopUpdate);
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
        self.send(request);
    }

    pub fn video_share_toggle(&self) {
        trace!("toggle video sharing");
        self.send(FileShareChange {});
    }

    pub fn change_settings(&self, request: SettingsChange) {
        trace!("change settings");
        self.send(request);
    }

    pub fn video_file_request(&self) {
        trace!("send video file request");
        self.send(FileRequest {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(config: &Config) -> (UiModel, MpscReceiver<UserInterfaceEvent>) {
        let ui = UserInterface::new(config);
        (ui.model, ui.ui_events)
    }

    fn videos<const N: usize>(names: [&str; N]) -> Vec<Video> {
        names.into_iter().map(Video::from).collect()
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
