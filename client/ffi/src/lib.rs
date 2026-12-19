//! niketsu for Kotlin and Swift, through UniFFI, and for a page in a
//! browser, through wasm-bindgen. This crate is a platform of the library
//! `niketsu`, as the desktop client is one: it brings the runtime, and passes
//! on what an app brings, its library of videos, where the password is kept
//! and its player. Without one it plays with mpv, which the app puts on its
//! `Screen`.
//!
//! An app starts [`Niketsu`], watches what it shows and asks for what its
//! user does. Words and tones come from core, as `client/ui/DESIGN.md` wants
//! it; an app draws. Which face the bindings have is chosen by the target: a
//! page is handed the same view as an app, as JSON where UniFFI hands
//! records (`web`).

use std::future::Future;
use std::sync::Arc;
use std::time::SystemTime;

use niketsu::fuzzy::best;
use niketsu::playlist::Video;
use niketsu::room::RoomName;
use niketsu::ui::{LineError, SettingsChange, Timespan, Tone, UiModel, recently_added};
#[cfg(uniffi)]
use passwords::Passwords;
#[cfg(uniffi)]
use player::Player;
#[cfg(uniffi)]
use screen::Screen;
use state::{Found, Said, SavedPlaylist};
#[cfg(uniffi)]
use state::{State, Watch};
#[cfg(uniffi)]
use tokio::runtime::Runtime;
#[cfg(uniffi)]
use videos::Videos;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod logcat;
#[cfg(uniffi)]
mod native;
#[cfg(uniffi)]
mod passwords;
mod player;
#[cfg(uniffi)]
mod screen;
mod state;
#[cfg(uniffi)]
mod videos;
#[cfg(any(test, target_arch = "wasm32"))]
mod web;
mod words;

#[cfg(uniffi)]
use native::CANNOT;
#[cfg(not(uniffi))]
use web::CANNOT;

#[cfg(uniffi)]
uniffi::setup_scaffolding!();

/// What an app says of where it runs.
#[cfg(uniffi)]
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
#[cfg(uniffi)]
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum StartError {
    #[error("{reason}")]
    Failed { reason: String },
}

#[cfg(uniffi)]
impl From<anyhow::Error> for StartError {
    fn from(error: anyhow::Error) -> Self {
        let reason = format!("{error:#}");
        Self::Failed { reason }
    }
}

/// A running niketsu. It stops when it is closed, and every [`Watch`] of it
/// ends.
#[cfg_attr(uniffi, derive(uniffi::Object))]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Niketsu {
    /// What only an app has.
    #[cfg(uniffi)]
    native: native::Running,
    /// What only a page has.
    #[cfg(target_arch = "wasm32")]
    page: web::Page,
    ui: UiModel,
}

/// What a user asks for, where it is plain: both faces export it.
#[cfg_attr(uniffi, uniffi::export)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Niketsu {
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
}

/// The face of Kotlin and Swift: what an app asks for besides.
#[cfg(uniffi)]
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
        let (native, ui) = native::start(platform, player, videos, passwords)?;
        Ok(Self { native, ui })
    }

    /// What the app shows and controls niketsu's own player with. Nothing
    /// where the app brought a player.
    pub fn screen(&self) -> Option<Arc<Screen>> {
        self.native.screen.clone()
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

    /// Adds the video that `text`, what the clipboard holds, names, as
    /// [`Niketsu::add_videos`] does. Says why not where it names none.
    pub fn add_from_clipboard(&self, text: String, after: Option<String>) -> Option<Said> {
        self.add_named(text, after)
    }

    /// The library folders are `folders` from now on.
    pub fn change_folders(&self, folders: Vec<String>) {
        self.ui.change_folders(folders);
    }

    /// The videos of the library that fit `query` best, the best first.
    pub async fn search_library(&self, query: String) -> Vec<Found> {
        let search = {
            let _in_runtime = self.native.runtime.as_ref().map(Runtime::enter);
            self.library_search(query)
        };
        search.await
    }

    /// The videos of the playlist that fit `query` best, the best first.
    pub fn search_playlist(&self, query: String) -> Vec<Found> {
        self.playlist_search(query)
    }

    /// The videos that came into the library within `timespan`, the newest
    /// first.
    pub fn recently_added(&self, timespan: Timespan) -> Vec<String> {
        self.added_within(timespan)
    }

    /// Reads the saved playlists again, and is done once they are read.
    pub async fn read_saved_playlists(&self) {
        self.saved_playlists_read().await;
    }

    /// The saved playlists that fit `query` best, the best first, as they
    /// were when they were last read.
    pub fn search_saved_playlists(&self, query: String) -> Vec<SavedPlaylist> {
        self.saved_playlists_search(query)
    }
}

/// What a user asks for that answers with a record or waits: each face
/// exports it in a form of its own, around these.
impl Niketsu {
    /// Adds the video that `text`, what the clipboard holds, names. Says why
    /// not where it names none.
    fn add_named(&self, text: String, after: Option<String>) -> Option<Said> {
        let Some(named) = Video::named(&text) else {
            let why = LineError::NotAVideo(text).sentence();
            return Some(Said::new(why, Tone::Error));
        };
        self.ui.add_videos(vec![named], after.map(video));
        None
    }

    /// The videos of the library that fit `query` best, the best first. The
    /// search starts at once, on the runtime of the caller.
    fn library_search(&self, query: String) -> impl Future<Output = Vec<Found>> + 'static {
        let library = self.ui.state.borrow().file_database.clone();
        let search = library.fuzzy_search(query);
        async move { search.await.into_iter().map(Found::from).collect() }
    }

    fn playlist_search(&self, query: String) -> Vec<Found> {
        let playlist = self.ui.state.borrow().playlist.clone();
        let found = best(playlist.iter().cloned(), &query);
        found.into_iter().map(Found::from).collect()
    }

    fn added_within(&self, timespan: Timespan) -> Vec<String> {
        let library = self.ui.state.borrow().file_database.clone();
        let videos = recently_added(&library, timespan, now());
        let names = videos.iter().map(|video| video.as_str().to_string());
        names.collect()
    }

    /// Asks for the saved playlists to be read again, and is done once they
    /// are.
    fn saved_playlists_read(&self) -> impl Future<Output = ()> + 'static {
        let mut state = self.ui.state.clone();
        let before = state.borrow_and_update().saved_playlists.clone();
        self.ui.read_saved_playlists();
        async move {
            // an error is that niketsu has stopped
            let read = state.wait_for(|now| !Arc::ptr_eq(&now.saved_playlists, &before));
            let _ = read.await;
        }
    }

    fn saved_playlists_search(&self, query: String) -> Vec<SavedPlaylist> {
        let saved = self.ui.state.borrow().saved_playlists.clone();
        let found = saved.fuzzy_search(&query);
        found.into_iter().map(SavedPlaylist::from).collect()
    }
}

/// The time now, which a browser tells only by a clock of its own.
fn now() -> SystemTime {
    use n0_future::time::SystemTime as Clock;
    let since = Clock::now().duration_since(Clock::UNIX_EPOCH);
    SystemTime::UNIX_EPOCH + since.unwrap_or_default()
}

fn video(name: String) -> Video {
    Video::from(name.as_str())
}

fn videos(names: Vec<String>) -> Vec<Video> {
    names.into_iter().map(video).collect()
}
