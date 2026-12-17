//! What niketsu keeps from one run to the next, and where: the config and
//! the playlists of the rooms.

use std::ffi::OsStr;
use std::fmt::Debug;
use std::fs::FileType;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use chrono::Local;
use futures::FutureExt;
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;
use tokio::sync::Semaphore;
use tracing::{error, warn};

use crate::config::{Config, PasswordStore};
use crate::playlist::file::{EXTENSION, NamedPlaylist, PlaylistBrowser, STAMP};
use crate::playlist::handler::PlaylistHandler;
use crate::room::RoomName;

/// Where a core keeps things: [`Files`], unless the platform has no files.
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

/// A playlist is written at a time.
static WRITING: Semaphore = Semaphore::const_new(1);

/// A [`Storage`] in files: the config, and a folder for each room with a
/// playlist for each run.
#[derive(Debug)]
pub struct Files {
    config: PathBuf,
    playlists: PathBuf,
    passwords: Box<dyn PasswordStore>,
    /// The name of this run's playlists: when it saved the first.
    run: OnceLock<String>,
}

impl Files {
    /// Keeps the config in the folder `config` and the playlists in the
    /// folder `data`, which are made when something is kept, and the room
    /// password in `passwords`.
    pub fn new(config: &Path, data: &Path, passwords: Box<dyn PasswordStore>) -> Self {
        Self {
            config: config.join("config.toml"),
            playlists: data.join("playlist"),
            passwords,
            run: OnceLock::new(),
        }
    }

    /// The config kept, or the one niketsu starts with.
    pub fn load_config(&self) -> Config {
        Config::load_from(&self.config, &*self.passwords).unwrap_or_else(|error| {
            warn!(%error, "no config loaded");
            Config::default()
        })
    }
}

impl Storage for Files {
    fn save_config(&self, config: &Config) -> Result<()> {
        config.save_to(&self.config, &*self.passwords)
    }

    fn save_playlist(&self, room: &RoomName, playlist: &PlaylistHandler) {
        let playlist = match serde_yaml::to_string(playlist) {
            Ok(playlist) => playlist,
            Err(error) => return error!(%error, "failed to serialize the playlist"),
        };
        let run = || Local::now().format(STAMP).to_string();
        let folder = self.playlists.join(room.as_str());
        let file = folder
            .join(self.run.get_or_init(run))
            .with_extension(EXTENSION);
        n0_future::task::spawn(async move {
            let _permit = WRITING.acquire().await;
            if let Err(error) = tokio::fs::create_dir_all(folder).await {
                error!(%error, "error creating directories");
            }
            if let Err(error) = tokio::fs::write(file, playlist).await {
                error!(%error, "error saving playlist");
            }
        });
    }

    /// Blocking, but it reads a single small file once per connection as
    /// host.
    fn latest_playlist(&self, room: &RoomName) -> Option<PlaylistHandler> {
        let files = playlists_in(&self.playlists.join(room.as_str()));
        let latest = files.iter().find_map(|file| read(file));
        if latest.is_none() {
            warn!(%room, "No playlist found");
        }
        latest
    }

    fn playlists(&self) -> BoxFuture<'static, PlaylistBrowser> {
        let playlists = self.playlists.clone();
        let read = async move {
            let read = tokio::task::spawn_blocking(move || read_all(&playlists)).await;
            read.unwrap_or_else(|error| {
                warn!(%error, "failed to read the saved playlists");
                PlaylistBrowser::default()
            })
        };
        read.boxed()
    }
}

/// The playlists of every room with a folder in `playlists`.
fn read_all(playlists: &Path) -> PlaylistBrowser {
    let rooms = entries(playlists, FileType::is_dir);
    let named = rooms.iter().flat_map(|folder| {
        let room = folder.file_name().and_then(OsStr::to_str);
        let room = room.map(RoomName::from);
        room.into_iter().flat_map(|room| {
            let files = playlists_in(folder).into_iter();
            files.filter_map(move |file| {
                Some(NamedPlaylist {
                    name: file.file_name()?.to_string_lossy().into_owned(),
                    room: room.clone(),
                    playlist: read(&file)?,
                })
            })
        })
    });
    named.collect()
}

/// The files of the playlists in the folder of a room, the newest first:
/// their names are when they were saved.
fn playlists_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = entries(folder, FileType::is_file);
    files.retain(|file| file.extension().is_some_and(|e| e == EXTENSION));
    files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    files
}

/// What of a `kind` is in `folder`.
fn entries(folder: &Path, kind: fn(&FileType) -> bool) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            warn!(?folder, %error, "failed to read folder");
            return Vec::new();
        }
    };
    let of_kind = |entry: &std::fs::DirEntry| entry.file_type().is_ok_and(|it| kind(&it));
    let entries = entries.filter_map(Result::ok).filter(of_kind);
    entries.map(|entry| entry.path()).collect()
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let content = std::fs::read_to_string(file)
        .inspect_err(|error| warn!(?file, %error, "failed reading file"))
        .ok()?;
    serde_yaml::from_str(&content)
        .inspect_err(|error| warn!(?file, %error, "failed parsing playlist"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::{Playlist, Video};

    #[derive(Debug)]
    struct NoPasswords;

    impl PasswordStore for NoPasswords {
        fn get(&self, _: &str) -> Result<Option<String>> {
            anyhow::bail!("no keyring")
        }

        fn set(&self, _: &str, _: &str) -> Result<()> {
            anyhow::bail!("no keyring")
        }

        fn delete(&self, _: &str) -> Result<()> {
            anyhow::bail!("no keyring")
        }
    }

    /// What is kept is found in the folders given, by the next run, and the
    /// newest playlist of a room is the one its host starts with.
    #[tokio::test]
    async fn what_one_run_keeps_the_next_one_finds() {
        let home = tempfile::tempdir().unwrap();
        let folders = [home.path().join("config"), home.path().join("data")];
        let files = || Files::new(&folders[0], &folders[1], Box::new(NoPasswords));
        let room = RoomName::from("lounge");
        assert!(files().latest_playlist(&room).is_none());

        let config = Config {
            username: "max".into(),
            ..Config::default()
        };
        files().save_config(&config).unwrap();
        assert_eq!(files().load_config(), config);

        let older = folders[1].join("playlist/lounge/2020-01-01_200000.yaml");
        std::fs::create_dir_all(older.parent().unwrap()).unwrap();
        std::fs::write(older, "playing: null\nplaylist: []\n").unwrap();
        let playlist = Playlist::from_iter(["a.mkv", "b.mkv"]);
        let playing = Video::from("b.mkv");
        files().save_playlist(
            &room,
            &PlaylistHandler::new(playlist.clone(), Some(&playing)),
        );

        let saved = async {
            loop {
                let saved = files().playlists().await;
                let of_room = saved.playlist_map().get(&room);
                let written = of_room.and_then(|saved| saved[0].playlist.get_current_video());
                if written.is_some() {
                    return saved;
                }
                tokio::task::yield_now().await;
            }
        };
        let wait = std::time::Duration::from_secs(10);
        let saved = tokio::time::timeout(wait, saved).await.unwrap();
        assert_eq!(saved.playlist_map()[&room].len(), 2);
        let latest = files().latest_playlist(&room).unwrap();
        assert_eq!(latest.get_playlist(), playlist);
        assert_eq!(latest.get_current_video(), Some(playing));
    }
}
