//! What a page keeps, in the browser's `localStorage`: the config, and the
//! playlists of the rooms as `Files` keeps them, one for each room and run,
//! named by when the run saved the first.

use std::future::{Future, ready};
use std::pin::Pin;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use niketsu::config::Config;
use niketsu::playlist::file::{NamedPlaylist, PlaylistBrowser, run_name};
use niketsu::playlist::handler::PlaylistHandler;
use niketsu::room::RoomName;
use niketsu::storage::Storage;
use serde::de::DeserializeOwned;
use tracing::warn;

/// A key of this page's. The nightly's begin with a word of their own: served
/// beside the release, as on GitHub Pages, it finds in the same storage what
/// the other keeps, which may be of another version.
macro_rules! key {
    ($key:literal) => {
        match option_env!("NIKETSU_NIGHTLY") {
            Some(_) => concat!("niketsu-nightly/", $key),
            None => concat!("niketsu/", $key),
        }
    };
}

const CONFIG: &str = key!("config");
/// Then the room, a slash, and the name of the run.
const PLAYLISTS: &str = key!("playlist/");
/// Read and written by the screens.
pub(super) const THEME: &str = key!("theme");

/// What the browser keeps for this page, if it keeps anything.
fn browser() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// The keys that start with `prefix`, the last in order first.
fn keys(prefix: &str) -> Vec<String> {
    let Some(browser) = browser() else {
        return Vec::new();
    };
    let length = browser.length().unwrap_or_default();
    let keys = (0..length).filter_map(|at| browser.key(at).ok().flatten());
    let mut keys: Vec<String> = keys.filter(|key| key.starts_with(prefix)).collect();
    keys.sort_by(|a, b| b.cmp(a));
    keys
}

fn read<T: DeserializeOwned>(key: &str) -> Option<T> {
    let kept = browser()?.get_item(key).ok()??;
    serde_json::from_str(&kept)
        .inspect_err(|error| warn!(key, %error, "what the browser kept cannot be read"))
        .ok()
}

fn room_prefix(room: &RoomName) -> String {
    format!("{PLAYLISTS}{}/", room.as_str())
}

#[derive(Debug, Default)]
pub(crate) struct Kept {
    /// The name of this run's playlists: when it saved the first.
    run: OnceLock<String>,
}

impl Kept {
    /// The config kept, or the one niketsu starts with.
    pub(crate) fn config() -> Config {
        read(CONFIG).unwrap_or_default()
    }
}

impl Storage for Kept {
    /// Without the password, which every script of the page could read, and
    /// without the folders, which are gone with the page.
    fn save_config(&self, config: &Config) -> Result<()> {
        let config = Config {
            password: String::new(),
            media_dirs: Vec::new(),
            ..config.clone()
        };
        let browser = browser().context("the browser keeps nothing for this page")?;
        let written = browser.set_item(CONFIG, &serde_json::to_string(&config)?);
        written.map_err(|_| anyhow!("the browser keeps no more for this page"))
    }

    fn save_playlist(&self, room: &RoomName, playlist: &PlaylistHandler) {
        let key = room_prefix(room) + self.run.get_or_init(run_name);
        let written = serde_json::to_string(playlist).map_err(anyhow::Error::from);
        let written = written.and_then(|playlist| {
            let browser = browser().context("the browser keeps nothing for this page")?;
            let kept = browser.set_item(&key, &playlist);
            kept.map_err(|_| anyhow!("the browser keeps no more for this page"))
        });
        if let Err(error) = written {
            warn!(%error, "the playlist is not kept");
        }
    }

    fn latest_playlist(&self, room: &RoomName) -> Option<PlaylistHandler> {
        keys(&room_prefix(room)).iter().find_map(|key| read(key))
    }

    fn playlists(&self) -> Pin<Box<dyn Future<Output = PlaylistBrowser> + Send>> {
        let named = keys(PLAYLISTS).into_iter().filter_map(|key| {
            let (room, name) = key.strip_prefix(PLAYLISTS)?.rsplit_once('/')?;
            Some(NamedPlaylist {
                name: name.to_string(),
                room: RoomName::from(room),
                playlist: read(&key)?,
            })
        });
        Box::pin(ready(named.collect()))
    }
}
