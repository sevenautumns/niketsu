use std::time::Duration;

use arcstr::ArcStr;
use async_trait::async_trait;

use super::playlist::Video;
use crate::config::Config;
use crate::file_database::FileStore;
use crate::playlist::Playlist;
use crate::room::{HistorySteps, UserList};

mod event;
mod message;
mod model;

pub mod action;
pub mod folders;
pub mod present;
pub mod selection;

pub use action::{Action, Kind, Parameter, Scope};
pub use event::*;
pub use folders::{
    FittingFolder, FolderSearch, above, browse_from, fitting_folders, folder_to_add, inside,
};
pub use message::*;
pub use model::*;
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

/// How soon after a click on a row a second one on it makes a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// What a terminal does with a drag that it keeps to itself.
pub const MARK_TEXT: &str = "Mark text";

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
