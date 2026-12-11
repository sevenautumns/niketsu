use std::path::PathBuf;
use std::time::Duration;

use arcstr::ArcStr;
use enum_dispatch::enum_dispatch;
use tokio::time::Instant;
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
    ReadyChange,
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

/// The user says they are ready, or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyChange {
    pub ready: bool,
}

impl EventHandler for ReadyChange {
    fn handle(self, model: &mut CoreModel) {
        trace!("ready change message");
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
pub struct FileShareChange {}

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

        ReadyChange { ready: true }.handle(&mut core.model);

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

        ReadyChange { ready: true }.handle(&mut core.model);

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
}
