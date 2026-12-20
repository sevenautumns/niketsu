use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::FileType;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime};
use futures::future::BoxFuture;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use once_cell::sync::Lazy;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use rayon::slice::ParallelSliceMut;
use tokio::sync::Semaphore;

use super::Video;
use super::handler::PlaylistHandler;
use crate::PROJECT_DIRS;
use crate::room::RoomName;
use crate::ui::LISTED_AT_MOST;
use crate::util::FuzzyResult;

static PLAYLIST_FOLDER: Lazy<Option<PathBuf>> =
    Lazy::new(|| PROJECT_DIRS.as_ref().map(|p| p.data_dir().join("playlist")));

/// How the name of a saved playlist's file says when it was saved.
const STAMP: &str = "%Y-%m-%d_%H%M%S";

static TIMESTAMP: Lazy<String> = Lazy::new(|| Local::now().format(STAMP).to_string());

static SAVE_PERMIT: Semaphore = Semaphore::const_new(1);

const EXTENSION: &str = "yaml";

#[derive(Default, Debug, Clone)]
pub struct PlaylistBrowser {
    playlist_map: BTreeMap<RoomName, Vec<NamedPlaylist>>,
}

/// Where the saved playlists are read from: [`PlaylistBrowser::read`],
/// but in a test, which says its own.
pub type SavedReader = fn() -> BoxFuture<'static, PlaylistBrowser>;

impl PlaylistBrowser {
    /// The saved playlists of every room, read from the data folder.
    pub fn read() -> BoxFuture<'static, PlaylistBrowser> {
        Box::pin(Self::get_all())
    }

    pub fn playlist_map(&self) -> &BTreeMap<RoomName, Vec<NamedPlaylist>> {
        &self.playlist_map
    }

    pub fn fuzzy_search(&self, query: &str) -> Vec<FuzzyResult<NamedPlaylist>> {
        let matcher = SkimMatcherV2::default();

        let mut lists = self
            .playlist_map
            .par_iter()
            .map(|(_, list)| list)
            .flatten()
            .filter_map(|playlist| {
                matcher
                    .fuzzy_indices(&playlist.title(), query)
                    .map(|(score, hits)| FuzzyResult {
                        score,
                        hits,
                        entry: playlist.clone(),
                    })
            })
            .collect::<Vec<_>>();
        lists.par_sort_by_key(|r| -r.score);
        lists.truncate(LISTED_AT_MOST);
        lists
    }

    fn get_playlist_folder() -> Option<&'static PathBuf> {
        let playlist = PLAYLIST_FOLDER.as_ref();
        if playlist.is_none() {
            tracing::error!("failed to get playlist folder")
        }
        playlist
    }

    async fn get_playlist_from_path(path: &Path) -> Option<PlaylistHandler> {
        let playlist = tokio::fs::read_to_string(path)
            .await
            .inspect_err(|error| tracing::warn!(?path, %error, "failed reading file"))
            .ok()?;
        serde_yaml::from_str(&playlist)
            .inspect_err(|error| tracing::warn!(?path, %error, "failed parsing playlist"))
            .ok()
    }

    /// The most recently saved playlist of `room`. Blocking, but it reads a
    /// single small file once per connection as host.
    pub fn latest_for_room(room: &RoomName) -> Option<PlaylistHandler> {
        let folder = Self::get_playlist_folder()?.join(room.as_str());
        let read_dir = std::fs::read_dir(&folder)
            .inspect_err(|error| tracing::warn!(?folder, %error, "failed to read folder"))
            .ok()?;
        let mut paths: Vec<PathBuf> = read_dir
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().as_ref().is_ok_and(FileType::is_file))
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e.eq(EXTENSION)))
            .collect();
        paths.sort_by_cached_key(|path| path.file_name().map(OsStr::to_os_string));
        for path in paths.iter().rev() {
            let playlist = std::fs::read_to_string(path)
                .inspect_err(|error| tracing::warn!(?path, %error, "failed reading file"))
                .ok()
                .and_then(|playlist| {
                    serde_yaml::from_str(&playlist)
                        .inspect_err(
                            |error| tracing::warn!(?path, %error, "failed parsing playlist"),
                        )
                        .ok()
                });
            if playlist.is_some() {
                return playlist;
            }
        }
        tracing::warn!(%room, "No playlist found");
        None
    }

    pub async fn get_all_paths_for_room(room: &RoomName) -> Vec<PathBuf> {
        let mut names = vec![];
        let Some(playlist_folder) = Self::get_playlist_folder() else {
            return vec![];
        };
        let room_folder = playlist_folder.join(room.as_str());
        let mut read_dir = match tokio::fs::read_dir(&room_folder).await {
            Ok(read_dir) => read_dir,
            Err(error) => {
                tracing::error!(?room_folder, %error, "failed to read folder");
                return vec![];
            }
        };
        while let Ok(Some(entry)) = read_dir.next_entry().await {
            let file_type = entry.file_type().await;
            if !file_type.as_ref().is_ok_and(FileType::is_file) {
                continue;
            }
            if entry.path().extension().is_some_and(|e| e.eq(EXTENSION)) {
                names.push(entry.path());
            }
        }
        names
    }

    pub async fn get_all_for_room(room: &RoomName) -> Vec<NamedPlaylist> {
        let mut paths = Self::get_all_paths_for_room(room).await;
        paths.sort_by_cached_key(|path| path.file_name().map(OsStr::to_os_string));
        let mut playlists = Vec::with_capacity(paths.len());
        for path in paths.iter().rev() {
            if let Some(playlist) = Self::get_playlist_from_path(path).await {
                let name = path
                    .file_name()
                    .and_then(OsStr::to_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| room.to_string());
                playlists.push(NamedPlaylist {
                    name,
                    room: room.clone(),
                    playlist,
                });
            }
        }
        playlists.shrink_to_fit();
        playlists
    }

    pub async fn get_all() -> PlaylistBrowser {
        let mut playlist_map = BTreeMap::new();
        let Some(playlist_folder) = Self::get_playlist_folder() else {
            return PlaylistBrowser::default();
        };
        let mut read_dir = match tokio::fs::read_dir(playlist_folder).await {
            Ok(read_dir) => read_dir,
            Err(error) => {
                tracing::warn!(%error, ?playlist_folder, "failed to read folder");
                return PlaylistBrowser::default();
            }
        };
        while let Ok(Some(entry)) = read_dir.next_entry().await {
            let file_type = entry.file_type().await;
            if !file_type.as_ref().is_ok_and(FileType::is_dir) {
                continue;
            }
            let Some(room) = entry
                .path()
                .file_name()
                .and_then(OsStr::to_str)
                .map(RoomName::from)
            else {
                continue;
            };
            let playlists = Self::get_all_for_room(&room).await;
            if !playlists.is_empty() {
                playlist_map.insert(room, playlists);
            }
        }
        PlaylistBrowser { playlist_map }
    }

    /// Writes `handler` down as the playlist of `room` for this run of
    /// niketsu, in the background.
    pub fn save(room: &RoomName, handler: &PlaylistHandler) {
        let Ok(playlist) = serde_yaml::to_string(handler)
            .inspect_err(|error| tracing::error!(%error, "failed to serialize the playlist"))
        else {
            return;
        };
        let Some(playlist_folder) = Self::get_playlist_folder() else {
            return;
        };
        let mut filepath = playlist_folder.join(room.as_str()).join(TIMESTAMP.as_str());
        filepath.set_extension(EXTENSION);

        tokio::task::spawn(async move {
            let permit = SAVE_PERMIT.acquire().await;

            #[allow(clippy::collapsible_if)]
            if let Some(parent) = filepath.parent() {
                if let Err(error) = tokio::fs::create_dir_all(parent).await {
                    tracing::error!(%error, "error creating directories");
                };
            }
            if let Err(error) = tokio::fs::write(filepath, playlist).await {
                tracing::error!(%error, "error saving playlist");
            };
            drop(permit);
        });
    }
}

/// The given playlists, each under its room, in the order given.
impl FromIterator<NamedPlaylist> for PlaylistBrowser {
    fn from_iter<T: IntoIterator<Item = NamedPlaylist>>(iter: T) -> Self {
        let mut playlist_map = BTreeMap::<RoomName, Vec<NamedPlaylist>>::new();
        for playlist in iter {
            let room = playlist.room.clone();
            playlist_map.entry(room).or_default().push(playlist);
        }
        Self { playlist_map }
    }
}

#[derive(Debug, Clone)]
pub struct NamedPlaylist {
    pub name: String,
    pub room: RoomName,
    // TODO maybe place this into an Arc
    pub playlist: PlaylistHandler,
}

impl NamedPlaylist {
    /// What a list of saved playlists calls this one: the room it is
    /// from, then when it was saved (`lounge, 8 Nov 2026 20:00`), or the
    /// name of its file without its ending where that is no such time. A
    /// search looks through this, and what it matched
    /// ([`FuzzyResult::hits`]) are places in it.
    pub fn title(&self) -> String {
        let stem = self
            .name
            .strip_suffix(EXTENSION)
            .and_then(|name| name.strip_suffix('.'))
            .unwrap_or(&self.name);
        match NaiveDateTime::parse_from_str(stem, STAMP) {
            Ok(saved) => format!("{}, {}", self.room, saved.format("%-d %b %Y %H:%M")),
            Err(_) => format!("{}, {stem}", self.room),
        }
    }

    /// The videos of the playlist, in their order.
    pub fn videos(&self) -> Vec<Video> {
        self.playlist.get_playlist().iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playlist::Playlist;

    #[test]
    fn a_saved_playlist_is_found_by_its_title_and_gives_its_videos() {
        let videos = Playlist::from_iter(["a.mkv", "b.mkv"]);
        let saved = NamedPlaylist {
            name: "evening".to_string(),
            room: arcstr::literal!("lounge"),
            playlist: PlaylistHandler::new(videos, None),
        };
        assert_eq!(saved.title(), "lounge, evening");
        assert_eq!(saved.videos(), ["a.mkv", "b.mkv"].map(Video::from));

        // what a search matched are places in the title
        let browser = PlaylistBrowser::from_iter([saved.clone()]);
        let found = browser.fuzzy_search("eve");
        let title: Vec<char> = saved.title().chars().collect();
        let matched: String = found[0].hits.iter().map(|hit| title[*hit]).collect();
        assert_eq!(matched, "eve");
    }

    #[test]
    fn a_saved_playlist_reads_as_its_room_and_when_it_was_saved() {
        let saved = |name: &str| NamedPlaylist {
            name: name.to_string(),
            room: arcstr::literal!("lounge"),
            playlist: PlaylistHandler::default(),
        };
        let dated = saved("2026-11-08_200000.yaml");
        assert_eq!(dated.title(), "lounge, 8 Nov 2026 20:00");
        // a file the user named reads as it is, without its ending
        assert_eq!(saved("evening.yaml").title(), "lounge, evening");

        let browser = PlaylistBrowser::from_iter([dated, saved("evening.yaml")]);
        let found = browser.fuzzy_search("nov");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entry.title(), "lounge, 8 Nov 2026 20:00");
    }

    #[test]
    fn test_fuzzy_search() {
        // Set up sample playlists
        let mut playlist_browser = PlaylistBrowser::default();

        let room = arcstr::literal!("Room 1");
        let playlists = vec![
            NamedPlaylist {
                name: "Chill Vibes".to_string(),
                room: room.clone(),
                playlist: PlaylistHandler::default(),
            },
            NamedPlaylist {
                name: "Upbeat Hits".to_string(),
                room: room.clone(),
                playlist: PlaylistHandler::default(),
            },
            NamedPlaylist {
                name: "Chill Beats".to_string(),
                room: room.clone(),
                playlist: PlaylistHandler::default(),
            },
        ];

        playlist_browser
            .playlist_map
            .insert(room.clone(), playlists);

        // Test cases
        let results = playlist_browser.fuzzy_search("Chill");
        assert_eq!(results.len(), 2); // "Chill Vibes" and "Chill Beats"

        let first_result = &results[0];
        assert!(first_result.entry.name.contains("Chill"));
        assert!(first_result.score > 0);

        let results_no_match = playlist_browser.fuzzy_search("Party");
        assert_eq!(results_no_match.len(), 0); // No matches for "Party"

        let results_partial_match = playlist_browser.fuzzy_search("Vibes");
        assert_eq!(results_partial_match.len(), 1); // Only "Chill Vibes" should match
        assert_eq!(results_partial_match[0].entry.name, "Chill Vibes");
    }
}
