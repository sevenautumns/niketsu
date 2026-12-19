use std::time::Duration;

use super::playlist::Video;
use crate::config::Config;
use crate::file_database::FileStore;
use crate::playlist::Playlist;
use crate::room::{HistorySteps, UserList};

mod event;
mod message;
mod model;
mod state;

pub mod action;
#[cfg(feature = "files")]
pub mod folders;
pub mod present;
pub mod selection;
pub mod themes;

pub use action::{Action, Kind, Offered, Parameter, Scope};
pub use event::*;
#[cfg(feature = "files")]
pub use folders::{
    FittingFolder, FolderSearch, above, browse_from, fitting_folders, folder_to_add, inside,
};
pub use message::*;
pub use model::*;
pub use present::{
    CUT_NAME_END, ChatLine, LISTED_AT_MOST, LibraryStatus, LineError, Listed, Pane, PlayerControl,
    PlaylistRow, RoomStatus, TextField, Timespan, Tone, UserRow, can_share_video,
    can_stream_from_user, clock, cut_off_note, help_fits, not_in_library_note, nothing_listed,
    playlist_place, port_note, recently_added, sharing_note, speed_name, switch, track_name,
    typed_port, video_count, waiting_note,
};
pub use selection::Selection;
pub(crate) use state::set;
pub use state::{UiState, channel};
pub use themes::Theme;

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
