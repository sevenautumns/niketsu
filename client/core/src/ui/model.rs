use arcstr::ArcStr;
use tokio::sync::mpsc::UnboundedSender as MpscSender;
use tokio::sync::watch;
use tracing::trace;

use super::*;
use crate::playlist::Video;
use crate::room::RoomName;

/// What a front end has of core: the state core shows, and a command for
/// everything a user can ask for. A command changes nothing here. Core
/// handles it and publishes the state that comes of it, before the room has
/// answered where the user is to see it at once.
///
/// Once core has stopped the state has no sender any more, and
/// [`changed`](watch::Receiver::changed) says so with an error.
#[derive(Clone, Debug)]
pub struct UiModel {
    pub state: watch::Receiver<UiState>,
    pub events: MpscSender<UserInterfaceEvent>,
}

impl UiModel {
    /// Adds `videos` to the playlist below the video `after`, which is the
    /// one the user has selected, and at the end when they have selected
    /// none.
    pub fn add_videos(&self, videos: Vec<Video>, after: Option<Video>) {
        trace!(?after, "add videos");
        self.send(PlaylistChange::Add { videos, after });
    }

    /// Takes each of `videos` off the playlist, wherever it is.
    pub fn remove_videos(&self, videos: Vec<Video>) {
        trace!("remove videos");
        self.send(PlaylistChange::Remove(videos));
    }

    /// Moves `videos` in front of the video `before`, and to the end
    /// without one.
    pub fn move_videos(&self, videos: Vec<Video>, before: Option<Video>) {
        trace!(?before, "move videos");
        self.send(PlaylistChange::Move { videos, before });
    }

    /// Puts `videos` below the video `after`, and at the end when the user
    /// has selected none. Unlike [`add_videos`](Self::add_videos) it moves a
    /// video the playlist holds already: for what the user copied or found
    /// in the playlist and wants in another place.
    pub fn place_videos(&self, videos: Vec<Video>, after: Option<Video>) {
        trace!(?after, "place videos");
        self.send(PlaylistChange::Place { videos, after });
    }

    /// Turns the order of `videos` around.
    pub fn reverse_videos(&self, videos: Vec<Video>) {
        trace!("reverse videos");
        self.send(PlaylistChange::Reverse(videos));
    }

    /// Plays `video` for the room.
    pub fn play(&self, video: Video) {
        trace!("play video");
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

    fn send(&self, event: impl Into<UserInterfaceEvent>) {
        let res = self.events.send(event.into()).map_err(anyhow::Error::from);
        crate::log_err!(res)
    }

    /// Sets the user ready, or not ready when they are.
    pub fn user_ready_toggle(&self) {
        trace!("toggle user ready");
        self.send(ReadyToggle);
    }

    pub fn send_message(&self, message: String) {
        trace!("send user message");
        self.send(UserMessage { message });
    }

    pub fn change_folders(&self, folders: Vec<String>) {
        trace!("change library folders");
        self.send(FileDatabaseChange::ChangeFolders(folders));
    }

    /// Asks for the saved playlists as they are now: one saved in this run
    /// is among them then.
    pub fn read_saved_playlists(&self) {
        trace!("read saved playlists");
        self.send(ReadSavedPlaylists);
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
