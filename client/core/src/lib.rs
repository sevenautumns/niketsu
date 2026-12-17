use std::sync::Arc;

use arcstr::ArcStr;
use config::Config;
use enum_dispatch::enum_dispatch;
use futures::future::OptionFuture;
use logging::ChatLogger;
use n0_future::task::{JoinError, JoinHandle};
use playlist::Video;
use playlist::file::PlaylistBrowser;
use playlist::handler::PlaylistHandler;
use room::{Followed, Role, RoomState};
use storage::Storage;
use tokio::sync::{mpsc, watch};
use tracing::{info, trace, warn};
use video_provider::VideoProviderTrait;

use self::communicator::*;
use self::file_database::*;
use self::heartbeat::Pacemaker;
use self::player::*;
use self::ui::*;
use self::user::UserStatus;
use self::video_provider::*;

pub mod builder;
pub mod chunk;
pub mod communicator;
pub mod config;
pub mod file_database;
pub mod fuzzy;
pub mod heartbeat;
pub mod logging;
pub mod player;
pub mod playlist;
pub mod room;
pub mod storage;
pub mod stream;
pub mod sync;
pub mod ui;
pub mod user;
pub mod util;
pub mod video_provider;

#[enum_dispatch]
pub trait EventHandler {
    fn handle(self, model: &mut CoreModel);
}

#[derive(Debug)]
pub struct CoreModel {
    pub communicator: Box<dyn CommunicatorTrait>,
    pub player: Box<dyn MediaPlayerTrait>,
    /// What the user is shown. This is its one sender: that it is gone
    /// tells every front end that core has stopped.
    pub ui: watch::Sender<UiState>,
    pub(crate) ui_events: mpsc::UnboundedReceiver<UserInterfaceEvent>,
    pub database: Box<dyn FileDatabaseTrait>,
    pub video_provider: Box<dyn VideoProviderTrait>,
    chat_logger: Option<ChatLogger>,
    pub config: Config,
    /// The name the room gave this user because another user went by the
    /// one they chose. It is not theirs, so it is not in the config, which
    /// is saved.
    pub(crate) given_name: Option<ArcStr>,
    pub ready: bool,
    pub running: bool,
    /// The room's state: the only word on its playlist, selection, play
    /// state, position and users.
    pub state: RoomState,
    /// Whether this core decides the state or takes it from a host.
    pub role: Role,
    pub(crate) followed: Followed,
    pub(crate) storage: Box<dyn Storage>,
    /// The read of the saved playlists, while it runs.
    pub(crate) saved_read: Option<JoinHandle<PlaylistBrowser>>,
}

impl CoreModel {
    /// The user changed the config: the UI is shown it and it is written
    /// down. Nobody has to ask for the writing, and nobody else does it.
    pub(crate) fn save_config(&mut self) {
        let config = Arc::new(self.config.clone());
        self.ui.send_if_modified(|ui| set(&mut ui.config, config));
        if let Err(error) = self.storage.save_config(&self.config) {
            let line = format!("Your settings could not be saved: {error}.");
            self.tell(PlayerMessage::error(line));
        }
    }

    /// Writes `line` into the user's chat.
    pub(crate) fn tell(&self, line: PlayerMessage) {
        self.ui.send_modify(|ui| ui.say(line));
    }

    /// Shows the user under the name they go by, ready or not.
    pub(crate) fn show_user(&self) {
        let user = UserStatus {
            name: self.name(),
            ready: self.ready,
            ..Default::default()
        };
        self.ui.send_if_modified(|ui| set(&mut ui.user, user));
    }

    /// The user is ready from now on, or is not.
    pub(crate) fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
        self.show_user();
    }

    /// Shows whether this user shares the playing video.
    pub(crate) fn show_sharing(&self, sharing: bool) {
        self.ui
            .send_if_modified(|ui| set(&mut ui.video_share, sharing));
    }

    /// Changes the config and saves it, if that changed anything.
    pub(crate) fn commit(&mut self, change: impl FnOnce(&mut Config)) {
        let before = self.config.clone();
        change(&mut self.config);
        if self.config != before {
            self.save_config();
        }
    }

    /// Persist the room's playlist and selection for the configured room.
    pub fn save_playlist(&self) {
        let playlist = self.state.playlist.clone();
        let saved = PlaylistHandler::new(playlist, self.state.video.as_ref());
        self.storage.save_playlist(&self.config.room, &saved);
    }

    /// Connects to the configured room, leaving the one connected to. That
    /// takes seconds, so the user sees at once that it goes on.
    pub fn connect(&mut self) {
        let name = self.config.room.clone();
        self.show_room_status(RoomStatus::Joining { name });
        self.show_room_failure(None);
        self.communicator.connect(self.config.endpoint());
    }

    /// Reads the saved playlists again: one saved in this run is among them
    /// then. The user is shown them once they are read.
    pub(crate) fn read_saved_playlists(&mut self) {
        self.saved_read = Some(n0_future::task::spawn(self.storage.playlists()));
    }

    fn show_saved_playlists(&mut self, read: Result<PlaylistBrowser, JoinError>) {
        self.saved_read = None;
        match read {
            Ok(saved) => self
                .ui
                .send_modify(|ui| ui.saved_playlists = Arc::new(saved)),
            Err(error) => warn!(%error, "failed to read the saved playlists"),
        }
    }

    /// Starts to share `file`, which the library opens.
    pub(crate) fn provide(&mut self, file: &FileEntry) {
        let open = self.database.open(file);
        self.video_provider
            .start_providing(file.file_name_arc(), open);
    }

    /// Stops providing the current file and tells the UI and the room.
    pub fn stop_sharing(&mut self) {
        self.video_provider.stop_providing();
        self.show_sharing(false);
        self.publish_status();
    }

    /// Carry auto-sharing over to the newly selected `video` if we are
    /// currently sharing and have the file; otherwise stop sharing. The
    /// room learns of a carried share once its file is open, and of the
    /// offer withdrawn until then from this user's status.
    pub(crate) fn reshare_or_stop(&mut self, video: Option<&Video>) {
        let offered = self.video_provider.offered();
        let file = video
            .filter(|_| self.config.auto_share && self.video_provider.sharing())
            .and_then(|video| self.database.find_file(video.as_str()));
        match file {
            Some(file) => self.provide(&file),
            None => self.video_provider.stop_providing(),
        }
        self.show_sharing(self.video_provider.sharing());
        if self.video_provider.offered() != offered {
            self.publish_status();
        }
    }
}

#[derive(Debug)]
pub struct Core {
    pub model: CoreModel,
}

impl Core {
    pub async fn run(mut self) {
        info!("starting core");
        self.model.read_saved_playlists();
        if self.model.config.joins_on_start() {
            info!("connecting to the configured room");
            self.model.connect();
        }
        self.run_loop().await;
    }

    pub async fn run_loop(mut self) {
        info!("enter main loop");
        let mut pacemaker = Pacemaker::default();
        while self.model.running {
            tokio::select! {
                com = self.model.communicator.receive() => {
                    trace!("handle communicator event");
                    com.handle(&mut self.model);
                }
                play = self.model.player.event() => {
                    trace!("handle player event");
                    play.handle(&mut self.model);
                }
                Some(ui) = self.model.ui_events.recv() => {
                    trace!("handle ui event");
                    ui.handle(&mut self.model);
                }
                video_provider = self.model.video_provider.event() => {
                    trace!("handle video provider event");
                    video_provider.handle(&mut self.model);
                }
                beat = pacemaker.recv() => {
                    trace!("handle pacemaker event");
                    beat.handle(&mut self.model);
                }
                Some(db) = self.model.database.event() => {
                    trace!("handle database event");
                    db.handle(&mut self.model);
                }
                Some(read) = OptionFuture::from(self.model.saved_read.as_mut()) => {
                    self.model.show_saved_playlists(read)
                }
                Some(message) = OptionFuture::from(self.model.chat_logger.as_mut().map(ChatLogger::recv)) => {
                    self.model.tell(message)
                }
            }
        }
        // the front ends close now, and do not wait for the player and the
        // network to be let go of
        drop(self.model.ui);
    }
}

#[macro_export]
macro_rules! log_err {
    ($result:expr) => {
        if let Err(error) = $result {
            tracing::error!(%error);
        }
    };
    ($result:expr, $default:expr) => {
        match $result {
            Ok(ok_val) => ok_val,
            Err(error) => {
                tracing::error!(%error);
                $default
            }
        }
    };
}

#[macro_export]
macro_rules! log_err_msg {
    ($result:expr, $msg:expr) => {
        if let Err(error) = $result {
            tracing::error!(%error, $msg);
        }
    };
    ($result:expr, $default:expr, $msg:expr) => {
        match $result {
            Ok(ok_val) => ok_val,
            Err(error) => {
                tracing::error!(%error, $msg);
                $default
            }
        }
    };
}
