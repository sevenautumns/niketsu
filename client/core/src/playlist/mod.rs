use std::ops::Deref;
use std::path::Path;
use std::slice::Iter;
use std::sync::Arc;

use arcstr::ArcStr;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::file_database::is_playable;
use crate::fuzzy::{FuzzyEntry, FuzzySearch, FuzzySearchable};

pub mod file;
pub mod handler;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct Video {
    #[serde(flatten)]
    inner: Arc<VideoInner>,
}

impl Video {
    /// The video that `text`, pasted or typed, names, without the spaces
    /// around it: a URL, or the name of a file mpv plays. Nothing for any
    /// other text, a path and several lines included. What the room holds
    /// already is read through `From`, which takes every name.
    pub fn named(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.contains('\n') {
            return None;
        }
        let video = Self::from(text);
        let is_name = !text.contains('/') && is_playable(Path::new(text));
        (video.is_url() || is_name).then_some(video)
    }

    /// The video the file at `path` is, by its own name as it is, if mpv
    /// plays it.
    pub fn of_file(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        is_playable(path).then(|| VideoInner::File(name.into()).into())
    }
}

impl FuzzyEntry for Video {
    fn key(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Debug for Video {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl Deref for Video {
    type Target = VideoInner;

    fn deref(&self) -> &Self::Target {
        self.inner.deref()
    }
}

impl From<VideoInner> for Video {
    fn from(value: VideoInner) -> Self {
        let inner = Arc::new(value);
        Self { inner }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum VideoInner {
    File(ArcStr),
    Url(Arc<Url>),
}

impl VideoInner {
    pub fn is_url(&self) -> bool {
        matches!(self, Self::Url(_))
    }

    pub fn as_str(&self) -> &str {
        match self {
            VideoInner::File(name) => name,
            VideoInner::Url(url) => url.as_str(),
        }
    }

    /// `value` as a URL if it has a host. A file name holds no slash, so
    /// it never has one, even when its text before a colon reads as a scheme.
    fn parse_url(value: &str) -> Option<Url> {
        Url::parse(value).ok().filter(Url::has_host)
    }
}

impl AsRef<str> for Video {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for Video {
    fn from(value: &str) -> Self {
        VideoInner::from(value).into()
    }
}

impl From<&str> for VideoInner {
    fn from(value: &str) -> Self {
        match Self::parse_url(value) {
            Some(url) => Self::Url(Arc::new(url)),
            None => Self::File(value.into()),
        }
    }
}

impl From<&ArcStr> for Video {
    fn from(value: &ArcStr) -> Self {
        VideoInner::from(value).into()
    }
}

impl From<&ArcStr> for VideoInner {
    fn from(value: &ArcStr) -> Self {
        match Self::parse_url(value) {
            Some(url) => Self::Url(Arc::new(url)),
            None => Self::File(value.clone()),
        }
    }
}

// TODO implement diffing with https://crates.io/crates/comparable
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    // #[serde(flatten)]
    playlist: Vec<Video>,
}

impl Playlist {
    pub fn iter(&self) -> Iter<'_, Video> {
        self.playlist.iter()
    }

    pub fn find(&self, video: &Video) -> Option<usize> {
        self.playlist
            .iter()
            .enumerate()
            .find(|(_, v)| v.eq(&video))
            .map(|(i, _)| i)
    }

    pub fn len(&self) -> usize {
        self.playlist.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.playlist.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Video> {
        self.playlist.get(index)
    }

    pub fn get_range(&self, from: usize, to: usize) -> impl Iterator<Item = &Video> {
        self.playlist.iter().skip(from).take(to - from + 1)
    }

    pub fn push(&mut self, video: Video) {
        if !self.contains(&video) {
            self.playlist.push(video);
        }
    }

    /// Adds `videos` below the video `after`, in the order given, and at the
    /// end without one, or when it is gone: where an added video lands is
    /// `client/ui/DESIGN.md` §7. A video the playlist holds already stays
    /// where it is, and one given twice is added once.
    pub fn add_after(&mut self, videos: impl IntoIterator<Item = Video>, after: Option<&Video>) {
        let added: Vec<Video> = videos
            .into_iter()
            .unique()
            .filter(|video| !self.contains(video))
            .collect();
        let row = self.below(after);
        self.playlist.splice(row..row, added);
    }

    /// Takes each of `videos` off the playlist, wherever it is. One the
    /// playlist does not hold is nothing to take off.
    pub fn remove(&mut self, videos: &[Video]) {
        self.playlist.retain(|video| !videos.contains(video));
    }

    /// Puts `videos` below the video `after`, in the order given, and at the
    /// end without one, or when it is gone. A video the playlist holds
    /// already is moved there, which [`add_after`](Self::add_after) would
    /// leave where it is; one given twice is put there once.
    pub fn place_after(&mut self, videos: impl IntoIterator<Item = Video>, after: Option<&Video>) {
        let placed: Vec<Video> = videos.into_iter().unique().collect();
        self.place(placed, self.below(after));
    }

    /// Where the first of `videos` is once [`place_after`](Self::place_after)
    /// has put them below the video `after`.
    pub fn landing(&self, videos: &[Video], after: Option<&Video>) -> usize {
        self.staying(videos, self.below(after))
    }

    /// Moves `videos`, in the order given, in front of the video `before`,
    /// and to the end without one, or when it is gone. One the playlist does
    /// not hold is nothing to move.
    pub fn move_before(&mut self, videos: impl IntoIterator<Item = Video>, before: Option<&Video>) {
        let moved: Vec<Video> = videos
            .into_iter()
            .unique()
            .filter(|video| self.contains(video))
            .collect();
        let row = before.and_then(|video| self.find(video));
        self.place(moved, row.unwrap_or(self.len()));
    }

    /// Turns the order of `videos` around, in the places they have.
    pub fn reverse(&mut self, videos: &[Video]) {
        let rows = self.playlist.iter().positions(|v| videos.contains(v));
        let rows: Vec<usize> = rows.collect();
        let pairs = rows.iter().zip(rows.iter().rev());
        for (front, back) in pairs.take(rows.len() / 2) {
            self.playlist.swap(*front, *back);
        }
    }

    /// The row below the video `after`: behind the last one without it.
    fn below(&self, after: Option<&Video>) -> usize {
        let row = after.and_then(|video| self.find(video));
        row.map_or(self.len(), |row| row + 1)
    }

    /// How many of the videos above `row` are none of `videos`: the row
    /// where those are, once they are put in front of the one at `row`.
    fn staying(&self, videos: &[Video], row: usize) -> usize {
        let above = self.playlist[..row].iter();
        above.filter(|video| !videos.contains(video)).count()
    }

    /// Puts `videos` in front of the one that is at `row` now.
    fn place(&mut self, videos: Vec<Video>, row: usize) {
        let row = self.staying(&videos, row);
        self.remove(&videos);
        self.playlist.splice(row..row, videos);
    }

    pub fn contains(&self, video: &Video) -> bool {
        self.playlist.contains(video)
    }
}

impl<'a> FromIterator<&'a str> for Playlist {
    fn from_iter<T: IntoIterator<Item = &'a str>>(iter: T) -> Self {
        let list = iter.into_iter().map(Video::from).collect();
        Self { playlist: list }
    }
}

impl FuzzySearchable<Video> for Playlist {
    fn fuzzy_search(&self, query: String) -> FuzzySearch<Video> {
        FuzzySearch::new(query, self.playlist.clone())
    }

    fn len(&self) -> usize {
        self.playlist.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(playlist: &Playlist) -> Vec<&str> {
        playlist.iter().map(|video| video.as_str()).collect()
    }

    fn videos<const N: usize>(names: [&str; N]) -> Vec<Video> {
        names.into_iter().map(Video::from).collect()
    }

    #[test]
    fn added_videos_land_below_the_selected_one_in_the_order_given() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.add_after(videos(["x", "y"]), Some(&"a".into()));
        assert_eq!(names(&playlist), ["a", "x", "y", "b", "c"]);

        playlist.add_after(videos(["z"]), Some(&"c".into()));
        assert_eq!(names(&playlist), ["a", "x", "y", "b", "c", "z"]);
    }

    #[test]
    fn added_videos_land_at_the_end_with_nothing_selected() {
        let mut playlist = Playlist::from_iter(["a", "b"]);
        playlist.add_after(videos(["x", "y"]), None);
        assert_eq!(names(&playlist), ["a", "b", "x", "y"]);

        let mut empty = Playlist::default();
        empty.add_after(videos(["x", "y"]), None);
        assert_eq!(names(&empty), ["x", "y"]);
    }

    #[test]
    fn added_videos_land_at_the_end_when_the_selected_one_is_gone() {
        let mut playlist = Playlist::from_iter(["a", "b"]);
        playlist.add_after(videos(["x"]), Some(&"gone".into()));
        assert_eq!(names(&playlist), ["a", "b", "x"]);
    }

    #[test]
    fn a_video_is_in_the_playlist_once_however_often_it_is_added() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.add_after(videos(["c", "x", "a", "x"]), Some(&"a".into()));
        assert_eq!(names(&playlist), ["a", "x", "b", "c"]);
    }

    #[test]
    fn videos_move_in_front_of_another_or_to_the_end() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d", "e"]);
        playlist.move_before(videos(["a", "b"]), Some(&"e".into()));
        assert_eq!(names(&playlist), ["c", "d", "a", "b", "e"]);

        playlist.move_before(videos(["a", "b"]), Some(&"c".into()));
        assert_eq!(names(&playlist), ["a", "b", "c", "d", "e"]);

        playlist.move_before(videos(["b"]), None);
        assert_eq!(names(&playlist), ["a", "c", "d", "e", "b"]);
    }

    #[test]
    fn videos_moved_among_themselves_stay_and_one_that_is_gone_stays_gone() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        for before in ["b", "c", "d"] {
            playlist.move_before(videos(["b", "c"]), Some(&before.into()));
            assert_eq!(names(&playlist), ["a", "b", "c", "d"], "before {before}");
        }
        playlist.move_before(videos(["gone"]), Some(&"a".into()));
        assert_eq!(names(&playlist), ["a", "b", "c", "d"]);
    }

    #[test]
    fn videos_are_removed_by_what_they_are() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        playlist.remove(&videos(["d", "b", "x"]));
        assert_eq!(names(&playlist), ["a", "c"]);

        playlist.remove(&[]);
        assert_eq!(names(&playlist), ["a", "c"]);
    }

    #[test]
    fn placed_videos_land_below_the_selected_one_wherever_they_were() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        // one from behind, one that is new, one from in front
        let placed = videos(["d", "x", "a"]);
        assert_eq!(playlist.landing(&placed, Some(&"b".into())), 1);
        playlist.place_after(placed, Some(&"b".into()));
        assert_eq!(names(&playlist), ["b", "d", "x", "a", "c"]);

        // below itself: it stays
        playlist.place_after(videos(["x"]), Some(&"x".into()));
        assert_eq!(names(&playlist), ["b", "d", "x", "a", "c"]);

        // the selected one is placed as well: below what stays in front
        playlist.place_after(videos(["d", "c"]), Some(&"d".into()));
        assert_eq!(names(&playlist), ["b", "d", "c", "x", "a"]);
    }

    #[test]
    fn placed_videos_land_at_the_end_with_nothing_selected() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.place_after(videos(["a", "x", "a"]), None);
        assert_eq!(names(&playlist), ["b", "c", "a", "x"]);

        let mut empty = Playlist::default();
        empty.place_after(videos(["x", "y"]), Some(&"gone".into()));
        assert_eq!(names(&empty), ["x", "y"]);
    }

    #[test]
    fn videos_are_turned_around_in_the_places_they_have() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d", "e"]);
        playlist.reverse(&videos(["b", "c", "d"]));
        assert_eq!(names(&playlist), ["a", "d", "c", "b", "e"]);

        // others came between them meanwhile
        playlist.reverse(&videos(["a", "c"]));
        assert_eq!(names(&playlist), ["c", "d", "a", "b", "e"]);

        playlist.reverse(&videos(["d", "gone"]));
        assert_eq!(names(&playlist), ["c", "d", "a", "b", "e"]);
    }

    #[test]
    fn test_is_url() {
        let file_video = Video::from("video.mp4");
        let url_video = Video::from("https://www.example.com/video.mp4");

        assert!(!file_video.is_url());
        assert!(url_video.is_url());
    }

    #[test]
    fn a_name_with_a_scheme_but_no_host_is_a_file() {
        for name in ["Re:Zero - 01.mkv", "Fate: Zero.mkv", "C:foo.mkv"] {
            assert!(Url::parse(name).is_ok(), "{name} parses as a URL");
            assert!(!Video::from(name).is_url(), "{name}");
            assert!(!Video::from(&ArcStr::from(name)).is_url(), "{name}");
        }
    }

    #[test]
    fn a_url_with_a_host_is_a_url() {
        let url = "https://www.example.com/watch/video.mp4?t=10&list=a";
        assert!(Video::from(url).is_url());
        assert!(Video::from(&ArcStr::from(url)).is_url());
        assert_eq!(Video::from(url).as_str(), url);
    }

    #[test]
    fn an_ordinary_name_is_a_file() {
        assert!(!Video::from("[Group] Show - 01.mkv").is_url());
    }

    #[test]
    fn only_a_url_or_the_name_of_what_mpv_plays_names_a_video() {
        let url = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
        assert_eq!(Video::named(url), Some(Video::from(url)));
        let name = "Re:Zero - 01.mkv";
        assert_eq!(Video::named(" Re:Zero - 01.mkv\n"), Some(Video::from(name)));

        let two_urls = format!("{url}\n{url}");
        for text in [
            "",
            "notes.txt",
            "Shall we watch this one?",
            "/videos/film.mkv",
            "file:///videos/film.mkv",
            "one.mkv\ntwo.mkv",
            &two_urls,
        ] {
            assert_eq!(Video::named(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_file_mpv_plays_is_a_video_by_its_own_name() {
        let of_file = |path| Video::of_file(Path::new(path));
        let video = of_file("/videos/ http:film.mkv").expect("mpv plays it");
        assert_eq!((video.as_str(), video.is_url()), (" http:film.mkv", false));
        assert_eq!(of_file("/videos/film.srt"), None);
    }

    #[test]
    fn a_saved_video_keeps_its_variant() {
        let file = Video::from("Re:Zero - 01.mkv");
        let url = Video::from("https://www.example.com/video.mp4");
        let saved = serde_yaml::to_string(&[&file, &url]).unwrap();
        assert_eq!(
            saved,
            "- File: Re:Zero - 01.mkv\n- Url: https://www.example.com/video.mp4\n"
        );
        let read: Vec<Video> = serde_yaml::from_str(&saved).unwrap();
        assert_eq!(read, [file, url]);
    }

    #[test]
    fn test_as_str_with_file() {
        let video_inner = Video::from("video.mp4");

        let inner_str = video_inner.as_str();

        assert_eq!(inner_str, "video.mp4");
    }

    #[test]
    fn test_as_str_with_url() {
        let video_inner = Video::from("https://www.example.com/video.mp4");

        let inner_str = video_inner.as_str();

        assert_eq!(inner_str, "https://www.example.com/video.mp4");
    }

    #[test]
    fn test_playlist_video_as_ref() {
        // Create a PlaylistVideo variant for testing
        let video = Video::from("video.mp4");

        // Use the AsRef<str> trait to get a reference to the string representation
        let video_ref: &str = video.as_ref();

        // Ensure that the reference matches the expected string
        assert_eq!(video_ref, "video.mp4");
    }

    #[test]
    fn test_initial_playlist_state() {
        let playlist = Playlist::default();
        assert_eq!(playlist.len(), 0);
        assert!(playlist.is_empty());
        assert_eq!(playlist.get(0), None);
    }

    #[test]
    fn test_append_to_playlist() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");

        playlist.push(video1.clone());
        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist.get(0), Some(&video1));

        playlist.push(video2.clone());
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.get(1), Some(&video2));
    }

    #[test]
    fn test_add_video_with_url_arcstr() {
        let mut playlist = Playlist::default();
        let video_url = ArcStr::from("https://www.example.com/video1.mp4");

        playlist.push(Video::from(&video_url));

        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist.get(0), Some(&Video::from(&video_url)));
    }

    #[test]
    fn test_get_range() {
        let mut playlist = Playlist::default();

        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");
        let video4 = Video::from("Video 4");
        let video5 = Video::from("Video 5");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video3.clone());
        playlist.push(video4.clone());
        playlist.push(video5.clone());

        // Get a range of videos from index 1 to 3 (inclusive).
        let range_result: Vec<_> = playlist.get_range(1, 3).collect();

        // Verify that the returned range contains the expected videos.
        assert_eq!(range_result.len(), 3);
        assert_eq!(range_result.first(), Some(&&video2));
        assert_eq!(range_result.get(1), Some(&&video3));
        assert_eq!(range_result.get(2), Some(&&video4));
    }

    #[test]
    fn test_iteration() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video3.clone());

        let mut iter = playlist.iter();

        assert_eq!(iter.next(), Some(&video1));
        assert_eq!(iter.next(), Some(&video2));
        assert_eq!(iter.next(), Some(&video3));
        assert_eq!(iter.next(), None);
    }

    // Test cloning the playlist.
    #[test]
    fn test_cloning() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");

        playlist.push(video1.clone());
        playlist.push(video2.clone());

        let cloned_playlist = playlist.clone();

        // Modify the original playlist.
        playlist.remove(std::slice::from_ref(&video1));

        // Verify that the cloned playlist remains unchanged.
        assert_eq!(cloned_playlist.len(), 2);
        assert_eq!(cloned_playlist.get(0), Some(&video1));
        assert_eq!(cloned_playlist.get(1), Some(&video2));
    }

    #[test]
    fn test_no_duplicate_elements() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("http://video_2");

        // Append Video 1 twice to create a duplicate.
        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video1.clone());

        // Verify that the duplicate Video 1 is not in the playlist.
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
    }
}
