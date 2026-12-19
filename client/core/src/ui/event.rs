use std::sync::Arc;
use std::time::Duration;

use arcstr::ArcStr;
use enum_dispatch::enum_dispatch;
use n0_future::time::Instant;
use tracing::{debug, trace};

use super::*;
use crate::communicator::Intent;
use crate::config::Config;
use crate::player::Source;
use crate::playlist::{Playlist, Video};
use crate::room::RoomName;
use crate::{CoreModel, EventHandler};

#[enum_dispatch(EventHandler)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserInterfaceEvent {
    PlaylistChange,
    PlaylistStep,
    VideoChange,
    Join,
    RoomChange,
    ReadyToggle,
    UserMessage,
    FileDatabaseChange,
    FileShareChange,
    SettingsChange,
    RestoreDefaults,
    FileRequest,
    ReadSavedPlaylists,
}

/// What the user changed of the playlist they are shown.
///
/// It says the change and not the playlist that comes of it, so that one
/// made before the front end has seen the last one undoes nothing of that.
/// And it names the videos and not their rows, which may be other ones by
/// now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistChange {
    /// [`Playlist::add_after`]
    Add {
        videos: Vec<Video>,
        after: Option<Video>,
    },
    /// [`Playlist::place_after`]
    Place {
        videos: Vec<Video>,
        after: Option<Video>,
    },
    /// [`Playlist::move_before`]
    Move {
        videos: Vec<Video>,
        before: Option<Video>,
    },
    /// [`Playlist::remove`]
    Remove(Vec<Video>),
    /// [`Playlist::reverse`]
    Reverse(Vec<Video>),
}

impl PlaylistChange {
    /// Makes the change to `playlist`.
    pub fn apply(self, playlist: &mut Playlist) {
        match self {
            Self::Add { videos, after } => playlist.add_after(videos, after.as_ref()),
            Self::Place { videos, after } => playlist.place_after(videos, after.as_ref()),
            Self::Move { videos, before } => playlist.move_before(videos, before.as_ref()),
            Self::Remove(videos) => playlist.remove(&videos),
            Self::Reverse(videos) => playlist.reverse(&videos),
        }
    }
}

impl EventHandler for PlaylistChange {
    fn handle(self, model: &mut CoreModel) {
        trace!(change = ?self, "playlist change message");
        let mut playlist = Playlist::clone(&model.ui.borrow().playlist);
        self.apply(&mut playlist);
        model.change_playlist(playlist);
    }
}

impl CoreModel {
    /// Asks the room for `playlist` in place of the one the user is shown.
    /// They are shown it before the room has taken it. The room is asked
    /// for nothing when it is the one they are shown.
    pub fn change_playlist(&mut self, playlist: Playlist) {
        let shown = Arc::new(playlist.clone());
        let show = |ui: &mut UiState| set(&mut ui.playlist, shown);
        if self.ui.send_if_modified(show) {
            self.request(Intent::Playlist(playlist));
        }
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

/// The user is shown the video as the playing one before the room has
/// taken it.
impl EventHandler for VideoChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("video change message");
        let video = Some(self.video);
        let shown = video.clone();
        model
            .ui
            .send_if_modified(|ui| set(&mut ui.playing_video, shown));
        model.request(Intent::Select {
            video,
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
        model.show_user();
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

/// The user says they are ready, or that they are not any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyToggle;

impl EventHandler for ReadyToggle {
    fn handle(self, model: &mut CoreModel) {
        trace!("ready toggle message");
        model.set_ready(!model.ready);
        model.publish_status();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserMessage {
    pub message: String,
}

/// The user reads their own line at once. The room's host stamps it with
/// the name the room knows this user by, and tells everyone else.
impl EventHandler for UserMessage {
    fn handle(self, model: &mut CoreModel) {
        trace!("user chat message");
        model.tell(PlayerMessage::new(
            self.message.clone(),
            MessageSource::UserMessage(model.name()),
            MessageLevel::Normal,
        ));
        model.request(Intent::Chat(self.message));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDatabaseChange {
    ChangeFolders(Vec<String>),
    StartUpdate,
    StopUpdate,
}

impl EventHandler for FileDatabaseChange {
    fn handle(self, model: &mut CoreModel) {
        match self {
            FileDatabaseChange::ChangeFolders(folders) => {
                trace!("filedatabase change folders message");
                model.commit(|config| config.media_dirs = folders.clone());
                model.database.change_folders(folders);
            }
            FileDatabaseChange::StartUpdate => {
                trace!("filedatabase start update message");
                if model.offers(Action::RescanLibrary) {
                    model.database.start_update()
                }
            }

            FileDatabaseChange::StopUpdate => {
                trace!("filedatabase stop update message");
                if model.offers(Action::StopScan) {
                    model.database.stop_update()
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileShareChange {}

impl EventHandler for FileShareChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("video share change message");
        let sharing = model.video_provider.sharing();
        let action = match sharing {
            true => Action::StopSharing,
            false => Action::ShareVideo,
        };
        if !model.offers(action) {
            return;
        }
        if sharing {
            return model.stop_sharing();
        }

        let Some(current_video) = model.state.video.clone() else {
            model.tell(PlayerMessage::error(
                "No video is playing, so there is nothing to share.",
            ));
            return;
        };

        let Some(file) = model.database.find_file(current_video.as_str()) else {
            model.tell(PlayerMessage::error(
                "This video is not in your library, so you cannot share it.",
            ));
            return;
        };

        model.provide(&file);
        model.show_sharing(true);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRequest {}

impl EventHandler for FileRequest {
    fn handle(self, model: &mut CoreModel) {
        trace!("video file request message");
        if !model.offers(Action::StreamFromUser) {
            return;
        }
        let Some(current_video) = model.state.video.clone() else {
            model.tell(PlayerMessage::error(
                "No video is playing, so there is nothing to stream.",
            ));
            return;
        };

        if model.database.find_file(current_video.as_str()).is_some() {
            model.tell(PlayerMessage::error(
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
            model.tell(PlayerMessage::error(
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

/// The settings `config` holds.
impl From<&Config> for SettingsChange {
    fn from(config: &Config) -> Self {
        Self {
            relay: config.relay.clone(),
            port: config.port,
            auto_connect: config.auto_connect,
            auto_share: config.auto_share,
        }
    }
}

impl EventHandler for SettingsChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("settings change message");
        let keep_sharing = model.offers(Action::SetKeepSharing);
        model.change_settings(|config| {
            config.relay = self.relay;
            config.port = self.port;
            config.auto_connect = self.auto_connect;
            if keep_sharing {
                config.auto_share = self.auto_share;
            }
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

/// The saved playlists are to be shown as they are now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadSavedPlaylists;

impl EventHandler for ReadSavedPlaylists {
    fn handle(self, model: &mut CoreModel) {
        trace!("read saved playlists message");
        model.read_saved_playlists();
    }
}

impl CoreModel {
    /// Whether the platform offers `action`. What a user asks for by one it
    /// does not offer is left undone.
    fn offers(&self, action: Action) -> bool {
        let offered = self.ui.borrow().offered.contains(action);
        if !offered {
            debug!(?action, "not offered here");
        }
        offered
    }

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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use mockall::predicate::eq;

    use super::*;
    use crate::builder::CoreBuilder;
    use crate::communicator::{EndpointInfo, MockCommunicatorTrait, OutgoingMessage, Relay};
    use crate::file_database::MockFileDatabaseTrait;
    use crate::player::MockMediaPlayerTrait;
    use crate::room::Role;
    use crate::storage::MockStorage;
    use crate::user::User;
    use crate::{Core, MockVideoProviderTrait};

    // What comes of a PlaylistChange and a VideoChange in the room is
    // covered by the dance suite (tests/dance), which asserts the converged
    // room state instead of pinning the handlers' call sequences on mocks.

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
        file_database: MockFileDatabaseTrait,
        video_provider: MockVideoProviderTrait,
        save_config: fn(&Config) -> anyhow::Result<()>,
    }

    impl Default for Mocks {
        fn default() -> Self {
            Self {
                communicator: MockCommunicatorTrait::with_peer(),
                file_database: MockFileDatabaseTrait::default(),
                video_provider: MockVideoProviderTrait::default(),
                save_config: record,
            }
        }
    }

    impl Mocks {
        fn core(self, config: Config) -> Core {
            let mut storage = MockStorage::default();
            storage.expect_save_config().returning(self.save_config);
            let (core, _ui) = CoreBuilder::builder()
                .communicator(Box::new(self.communicator))
                .player(Box::new(MockMediaPlayerTrait::default()))
                .file_database(Box::new(self.file_database))
                .video_provider(Box::new(self.video_provider))
                .config(config)
                .storage(Box::new(storage))
                .build();
            core
        }

        /// A core that follows a host, which hears everything that is
        /// asked of it and never answers.
        fn follower(mut self) -> Core {
            self.communicator.expect_send().return_const(());
            self.video_provider.expect_offered().return_const(None);
            let mut core = self.core(Config::default());
            core.model.role = Role::follower();
            let mut player = MockMediaPlayerTrait::default();
            player.expect_is_paused().return_const(None);
            core.model.player = Box::new(player);
            core
        }
    }

    /// The names of the playlist the user of `core` is shown.
    fn shown_playlist(core: &Core) -> Vec<String> {
        let shown = core.model.ui.borrow();
        let names = shown.playlist.iter().map(|video| video.as_str().into());
        names.collect()
    }

    fn videos<const N: usize>(names: [&str; N]) -> Vec<Video> {
        names.into_iter().map(Video::from).collect()
    }

    #[test]
    fn an_edit_is_shown_before_the_host_answers_and_the_next_one_builds_on_it() {
        let mut core = Mocks::default().follower();
        let add = |names, after: Option<&str>| PlaylistChange::Add {
            videos: videos(names),
            after: after.map(Video::from),
        };

        add(["a", "c"], None).handle(&mut core.model);
        add(["b", "x"], Some("a")).handle(&mut core.model);
        PlaylistChange::Remove(videos(["x"])).handle(&mut core.model);
        // as when the player has loaded its video meanwhile
        core.model.follow(Instant::now());

        assert_eq!(shown_playlist(&core), ["a", "b", "c"]);
        let room = &core.model.state.playlist;
        assert!(room.is_empty(), "the room's is the host's to say");
    }

    #[test]
    fn an_edit_that_changes_nothing_wakes_nobody_and_asks_for_nothing() {
        let mut core = Mocks::default().follower();
        let add = PlaylistChange::Add {
            videos: videos(["a", "b"]),
            after: None,
        };
        add.clone().handle(&mut core.model);
        let shown = core.model.ui.subscribe();
        let sent = |core: &Core| match &core.model.role {
            Role::Follower { sync, .. } => sync.sent,
            Role::Authority(_) => panic!("not a follower"),
        };
        let before = sent(&core);

        add.handle(&mut core.model);
        PlaylistChange::Remove(videos(["gone"])).handle(&mut core.model);
        PlaylistChange::Reverse(videos(["a"])).handle(&mut core.model);

        assert_eq!(shown.has_changed().ok(), Some(false));
        assert_eq!(sent(&core), before);
    }

    #[test]
    fn joining_a_room_saves_the_room_and_its_password() {
        let password = String::from("passwd");
        let room = arcstr::literal!("room1");
        let config = Config {
            username: arcstr::literal!("max"),
            relay: "relay.example".to_string(),
            ..Default::default()
        };
        let joined = Config {
            room: room.clone(),
            password: password.clone(),
            ..config.clone()
        };
        let endpoint = EndpointInfo {
            relay: Relay {
                name: "relay.example".to_string(),
                port: 7766,
                peer: None,
            },
            password: password.clone(),
            room: room.clone(),
        };

        let mut mocks = Mocks::default();
        mocks
            .communicator
            .expect_connect()
            .once()
            .with(eq(endpoint))
            .return_const(());
        let mut core = mocks.core(config);

        RoomChange { password, room }.handle(&mut core.model);

        assert_eq!(*core.model.ui.borrow().config, joined);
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

        // saved once: the name, the room and the password
        let mut mocks = Mocks::default();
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

        assert_eq!(*core.model.ui.borrow().config, joined);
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

        ReadyToggle.handle(&mut core.model);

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
        let mut mocks = Mocks::default();
        mocks.video_provider.expect_offered().return_const(None);
        mocks.communicator.expect_connect().once().return_const(());
        mocks
            .communicator
            .expect_send()
            .once()
            .with(eq(message))
            .return_const(());
        let mut core = mocks.core(config.clone());
        core.model.role = Role::follower();
        core.model.given_name = Some(arcstr::literal!("max_synergy"));

        let join = Join {
            username: chosen.clone(),
            room: config.room.clone(),
            password: config.password.clone(),
        };
        join.handle(&mut core.model);

        assert_eq!(core.model.name(), chosen);
        assert_eq!(saved(), [renamed]);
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
        let folders = vec!["/videos".to_string(), "/music".to_string()];
        let changed = Config {
            media_dirs: folders.clone(),
            ..Default::default()
        };

        let mut mocks = Mocks::default();
        let file_database = &mut mocks.file_database;
        // which of them are new, and so to scan, is the library's to say
        file_database
            .expect_change_folders()
            .once()
            .with(eq(folders.clone()))
            .return_const(());
        let mut core = mocks.core(Config::default());

        FileDatabaseChange::ChangeFolders(folders).handle(&mut core.model);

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
        let mut core = Mocks::default().core(Config::default());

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

        let mut mocks = Mocks::default();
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
        let mut mocks = Mocks::default();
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

        let mut mocks = Mocks::default();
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
        let mocks = Mocks {
            save_config: refuse,
            ..Default::default()
        };
        let mut core = mocks.core(Config::default());

        let change = SettingsChange {
            relay: changed.relay.clone(),
            port: changed.port,
            auto_connect: false,
            auto_share: true,
        };
        change.handle(&mut core.model);

        let shown = core.model.ui.borrow().clone();
        let lines: Vec<ChatLine> = shown
            .messages
            .iter()
            .map(|line| ChatLine::new(line, "max"))
            .collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].tone, Tone::Error);
        assert_eq!(
            lines[0].text,
            "Your settings could not be saved: disk full."
        );
        // the change holds for as long as niketsu runs
        assert_eq!(*shown.config, changed);
        assert_eq!(core.model.config, changed);
    }
}
