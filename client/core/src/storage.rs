//! What niketsu keeps from one run to the next, and where: the config and
//! the playlists of the rooms.

use std::fmt::Debug;

use anyhow::Result;
use futures::future::BoxFuture;

use crate::config::Config;
use crate::playlist::file::PlaylistBrowser;
use crate::playlist::handler::PlaylistHandler;
use crate::room::RoomName;

#[cfg(feature = "files")]
mod files;

#[cfg(feature = "files")]
pub use files::Files;

/// Where a core keeps things: `Files`, unless the platform has no files.
/// A test hands in its own, so that none touches the user's.
#[cfg_attr(test, mockall::automock)]
pub trait Storage: Debug + Send {
    /// Keeps `config`, in place of the one kept before.
    fn save_config(&self, config: &Config) -> Result<()>;
    /// Keeps `playlist` as the one `room` has in this run, in the
    /// background.
    fn save_playlist(&self, room: &RoomName, playlist: &PlaylistHandler);
    /// The playlist `room` was last left with, from which its host starts
    /// it.
    fn latest_playlist(&self, room: &RoomName) -> Option<PlaylistHandler>;
    /// Every playlist kept, of every room, the newest of a room first.
    fn playlists(&self) -> BoxFuture<'static, PlaylistBrowser>;
}
