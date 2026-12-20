use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use rayon::slice::ParallelSliceMut;

use super::Video;
use super::handler::PlaylistHandler;
use crate::room::RoomName;
use crate::ui::LISTED_AT_MOST;
use crate::util::FuzzyResult;

/// How the name of a saved playlist's file says when it was saved.
pub(crate) const STAMP: &str = "%Y-%m-%d_%H%M%S";

pub(crate) const EXTENSION: &str = "yaml";

/// What a run names the playlists it saves, one for each room: when it
/// saved the first. A storage without files names them so as well, and
/// [`NamedPlaylist::title`] reads it.
pub fn run_name() -> String {
    format!("{}.{EXTENSION}", chrono::Local::now().format(STAMP))
}

/// The saved playlists of every room.
#[derive(Default, Debug, Clone)]
pub struct PlaylistBrowser {
    playlist_map: BTreeMap<RoomName, Vec<NamedPlaylist>>,
}

impl PlaylistBrowser {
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
