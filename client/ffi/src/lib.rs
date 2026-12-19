//! niketsu for Kotlin and Swift, through UniFFI. This crate is a platform of
//! the library `niketsu`, as the desktop client is one: it brings the
//! runtime, and passes on what an app brings, its library of videos, where
//! the password is kept and its player. Without one it plays with mpv, which
//! the app puts on its [`Screen`].
//!
//! An app starts [`Niketsu`], watches what it shows ([`Niketsu::watch`]) and
//! asks for what its user does. Words and tones come from core, as
//! `client/ui/DESIGN.md` wants it; an app draws.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use niketsu::file_database::{FileDatabase, FileDatabaseTrait};
use niketsu::fuzzy::best;
use niketsu::playlist::Video;
use niketsu::room::RoomName;
use niketsu::storage::Files;
use niketsu::ui::{Action, LineError, SettingsChange, Timespan, Tone, UiModel, recently_added};
use niketsu_mpv::Mpv;
use passwords::{AppPasswords, Passwords};
use player::{AppPlayer, Player};
use screen::Screen;
use state::{Found, Said, SavedPlaylist, State, Watch};
use tokio::runtime::Runtime;
use videos::{AppVideos, Videos};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod logcat;
mod passwords;
mod player;
mod screen;
mod state;
mod videos;
mod words;

uniffi::setup_scaffolding!();

/// What an app cannot do: nothing a desktop can.
const CANNOT: &[Action] = &[];

/// What an app says of where it runs.
#[derive(uniffi::Record)]
pub struct Platform {
    /// The folder for the config, and the one for the saved playlists.
    pub config_folder: String,
    pub data_folder: String,
    /// Whether users in the same network find each other there, by mDNS.
    /// iOS allows it only with the entitlement for multicast, Android only
    /// while the app holds a multicast lock.
    pub local_network: bool,
}

/// Why niketsu did not start.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum StartError {
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<anyhow::Error> for StartError {
    fn from(error: anyhow::Error) -> Self {
        let reason = format!("{error:#}");
        Self::Failed { reason }
    }
}

/// A running niketsu. It stops when it is closed, and every [`Watch`] of it
/// ends.
#[derive(uniffi::Object)]
pub struct Niketsu {
    ui: UiModel,
    /// Nothing where the app brought a player.
    screen: Option<Arc<Screen>>,
    /// There until this is dropped.
    runtime: Option<Runtime>,
}

impl Drop for Niketsu {
    /// The last one who has this may be on a thread of the runtime, which
    /// may not wait for the others.
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[uniffi::export]
impl Niketsu {
    /// Starts niketsu with the config it kept. Without `player` it plays
    /// with mpv, on its [`Niketsu::screen`]; a process has one such niketsu
    /// at a time. Without `videos` it scans
    /// the library folders itself, by their paths. Without `passwords` the
    /// password of the room is kept in the config.
    #[uniffi::constructor]
    pub fn start(
        platform: Platform,
        player: Option<Arc<dyn Player>>,
        videos: Option<Arc<dyn Videos>>,
        passwords: Option<Arc<dyn Passwords>>,
    ) -> Result<Self, StartError> {
        #[cfg(target_os = "android")]
        android::ensure_attached()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)?;
        // the scan of the library starts with it
        let _in_runtime = runtime.enter();
        let storage = Files::new(
            Path::new(&platform.config_folder),
            Path::new(&platform.data_folder),
            Box::new(AppPasswords(passwords)),
        );
        let config = storage.load_config();
        let library: Box<dyn FileDatabaseTrait> = match videos {
            Some(videos) => Box::new(AppVideos::new(videos, config.media_dirs.clone())),
            None => Box::new(FileDatabase::new(&config.media_dirs)),
        };
        #[cfg(target_os = "android")]
        let data = std::path::PathBuf::from(&platform.data_folder);
        let screen = Arc::new(OnceLock::new());
        let made = screen.clone();
        let (ui, run) = niketsu::Niketsu::builder()
            .player(Box::new(move |fetch| {
                if let Some(player) = player {
                    return Ok(Box::new(AppPlayer::new(player, fetch)));
                }
                let mpv = Mpv::embedded(fetch)?;
                #[cfg(target_os = "android")]
                if let Err(error) = android::certificates(&data).and_then(|it| mpv.trust(&it)) {
                    tracing::warn!(%error, "mpv plays no video of the web");
                }
                made.get_or_init(|| Arc::new(Screen::new(mpv.screen())));
                Ok(Box::new(mpv))
            }))
            .file_database(library)
            .config(config)
            .storage(Box::new(storage))
            .local_network(platform.local_network)
            .cannot(CANNOT)
            .build()?;
        runtime.spawn(run);
        drop(_in_runtime);
        Ok(Self {
            ui,
            screen: screen.get().cloned(),
            runtime: Some(runtime),
        })
    }

    /// What the app shows and controls niketsu's own player with. Nothing
    /// where the app brought a player.
    pub fn screen(&self) -> Option<Arc<Screen>> {
        self.screen.clone()
    }

    /// What niketsu shows, from now on. Each watch sees every change by
    /// itself.
    pub fn watch(&self) -> Watch {
        Watch::new(self.ui.state.clone())
    }

    /// What niketsu shows now.
    pub fn state(&self) -> State {
        State::new(self.ui.state.borrow().clone())
    }

    pub fn join_room(&self, username: String, room: String, password: String) {
        self.ui
            .join_room(username.into(), RoomName::from(room), password);
    }

    pub fn toggle_ready(&self) {
        self.ui.user_ready_toggle();
    }

    pub fn send_message(&self, message: String) {
        self.ui.send_message(message);
    }

    /// Adds the videos called `names` below the video `after`, the one the
    /// user has selected, or at the end.
    pub fn add_videos(&self, names: Vec<String>, after: Option<String>) {
        self.ui.add_videos(videos(names), after.map(video));
    }

    /// Adds the video that `text`, what the clipboard holds, names, as
    /// [`Niketsu::add_videos`] does. Says why not where it names none.
    pub fn add_from_clipboard(&self, text: String, after: Option<String>) -> Option<Said> {
        let Some(named) = Video::named(&text) else {
            let why = LineError::NotAVideo(text).sentence();
            return Some(Said::new(why, Tone::Error));
        };
        self.ui.add_videos(vec![named], after.map(video));
        None
    }

    pub fn remove_videos(&self, names: Vec<String>) {
        self.ui.remove_videos(videos(names));
    }

    /// Moves videos in front of the video `before`, or to the end.
    pub fn move_videos(&self, names: Vec<String>, before: Option<String>) {
        self.ui.move_videos(videos(names), before.map(video));
    }

    pub fn play(&self, name: String) {
        self.ui.play(video(name));
    }

    pub fn undo_playlist_change(&self) {
        self.ui.undo_playlist_change();
    }

    pub fn redo_playlist_change(&self) {
        self.ui.redo_playlist_change();
    }

    /// Starts to share the playing video, or stops it.
    pub fn toggle_sharing(&self) {
        self.ui.video_share_toggle();
    }

    /// Plays the video from a user who shares it.
    pub fn stream_from_user(&self) {
        self.ui.video_file_request();
    }

    /// The library folders are `folders` from now on.
    pub fn change_folders(&self, folders: Vec<String>) {
        self.ui.change_folders(folders);
    }

    pub fn rescan_library(&self) {
        self.ui.start_db_update();
    }

    pub fn stop_scan(&self) {
        self.ui.stop_db_update();
    }

    pub fn change_settings(
        &self,
        relay: String,
        port: u16,
        join_on_start: bool,
        keep_sharing: bool,
    ) {
        self.ui.change_settings(SettingsChange {
            relay,
            port,
            auto_connect: join_on_start,
            auto_share: keep_sharing,
        });
    }

    pub fn restore_defaults(&self) {
        self.ui.restore_defaults();
    }

    /// The videos of the library that fit `query` best, the best first.
    pub async fn search_library(&self, query: String) -> Vec<Found> {
        let library = self.ui.state.borrow().file_database.clone();
        let search = {
            let _in_runtime = self.runtime.as_ref().map(Runtime::enter);
            library.fuzzy_search(query)
        };
        search.await.into_iter().map(Found::from).collect()
    }

    /// The videos of the playlist that fit `query` best, the best first.
    pub fn search_playlist(&self, query: String) -> Vec<Found> {
        let playlist = self.ui.state.borrow().playlist.clone();
        let found = best(playlist.iter().cloned(), &query);
        found.into_iter().map(Found::from).collect()
    }

    /// The videos that came into the library within `timespan`, the newest
    /// first.
    pub fn recently_added(&self, timespan: Timespan) -> Vec<String> {
        let library = self.ui.state.borrow().file_database.clone();
        let videos = recently_added(&library, timespan, SystemTime::now());
        let names = videos.iter().map(|video| video.as_str().to_string());
        names.collect()
    }

    /// Reads the saved playlists again, and is done once they are read.
    pub async fn read_saved_playlists(&self) {
        let mut state = self.ui.state.clone();
        let before = state.borrow_and_update().saved_playlists.clone();
        self.ui.read_saved_playlists();
        // an error is that niketsu has stopped
        let read = state.wait_for(|now| !Arc::ptr_eq(&now.saved_playlists, &before));
        let _ = read.await;
    }

    /// The saved playlists that fit `query` best, the best first, as they
    /// were when they were last read.
    pub fn search_saved_playlists(&self, query: String) -> Vec<SavedPlaylist> {
        let saved = self.ui.state.borrow().saved_playlists.clone();
        let found = saved.fuzzy_search(&query);
        found.into_iter().map(SavedPlaylist::from).collect()
    }
}

fn video(name: String) -> Video {
    Video::from(name.as_str())
}

fn videos(names: Vec<String>) -> Vec<Video> {
    names.into_iter().map(video).collect()
}
