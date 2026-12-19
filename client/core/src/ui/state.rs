//! What core shows the user, as one value: a [`UiState`].
//!
//! Core holds the one sender of it. A front end holds a receiver of its
//! own, which knows what it has seen: there may be any number of them. One
//! that draws only what changed compares the parts of two states, the large
//! ones with [`Arc::ptr_eq`].

use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use super::*;
use crate::playlist::file::PlaylistBrowser;
use crate::user::UserStatus;
use crate::util::RingBuffer;

/// How many lines of the chat are kept.
const CHAT_LINES_KEPT: usize = 1000;

/// Everything core shows the user. A state never changes: core publishes
/// another one. What is large in it is shared between the two while it is
/// the same, so a clone is cheap.
#[derive(Debug, Clone)]
pub struct UiState {
    pub file_database: Arc<FileStore>,
    pub file_database_status: f32,
    /// The room's playlist, with what this user changed of it that the room
    /// has not taken yet.
    pub playlist: Arc<Playlist>,
    /// Whether a change of the playlist can be undone, and one redone.
    pub playlist_steps: HistorySteps,
    /// The video the room plays, or the one this user picked that the room
    /// does not play yet.
    pub playing_video: Option<Video>,
    pub user_list: Arc<UserList>,
    /// The saved playlists, as they were when they were last read: none
    /// until they are.
    pub saved_playlists: Arc<PlaylistBrowser>,
    /// The user of this front end.
    pub user: UserStatus,
    pub messages: Arc<RingBuffer<PlayerMessage>>,
    pub video_share: bool,
    /// Whether this user is in a room, and in which.
    pub room_status: RoomStatus,
    /// Why this user is in no room, if one was lost or could not be joined,
    /// until they ask for a room again or are in one. The chat says it too.
    pub room_failure: Option<String>,
    /// The config as core has it and has saved it. A form fills from it;
    /// nothing but core changes or writes it.
    pub config: Arc<Config>,
    /// What the platform offers. A front end offers no other action.
    pub offered: Offered,
}

impl UiState {
    /// What is shown before anything has happened: who the user is, and
    /// what is `offered` here.
    pub fn new(config: &Config, offered: Offered) -> Self {
        let user = UserStatus {
            name: config.username.clone(),
            ..Default::default()
        };
        Self {
            file_database: Arc::default(),
            file_database_status: 0.0,
            playlist: Arc::default(),
            playlist_steps: HistorySteps::default(),
            playing_video: None,
            user_list: Arc::default(),
            saved_playlists: Arc::default(),
            user,
            messages: Arc::new(RingBuffer::new(CHAT_LINES_KEPT)),
            video_share: false,
            room_status: RoomStatus::default(),
            room_failure: None,
            config: Arc::new(config.clone()),
            offered,
        }
    }

    /// Writes `line` into the chat.
    pub fn say(&mut self, line: PlayerMessage) {
        Arc::make_mut(&mut self.messages).push(line);
    }
}

/// Makes `part` of a state `value`, and says whether that changed it: what
/// [`watch::Sender::send_if_modified`] asks, so that nobody is woken for a
/// state that is the same.
pub(crate) fn set<T: PartialEq>(part: &mut T, value: T) -> bool {
    let changed = *part != value;
    if changed {
        *part = value;
    }
    changed
}

/// The two channels between core and a front end: the front end's end, then
/// the two that are core's, for the state it shows and for what the user
/// asks of it.
pub fn channel(
    config: &Config,
    offered: Offered,
) -> (
    UiModel,
    watch::Sender<UiState>,
    mpsc::UnboundedReceiver<UserInterfaceEvent>,
) {
    let (shown, state) = watch::channel(UiState::new(config, offered));
    let (events, asked) = mpsc::unbounded_channel();
    (UiModel { state, events }, shown, asked)
}
