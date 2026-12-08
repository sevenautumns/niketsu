use std::ops::{Bound, Deref, Range, RangeBounds};
use std::slice::{Iter, SliceIndex};
use std::sync::Arc;

use arcstr::ArcStr;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::fuzzy::{FuzzyEntry, FuzzySearch, FuzzySearchable};

pub mod file;
pub mod handler;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    #[serde(flatten)]
    inner: Arc<VideoInner>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

    pub fn move_video(&mut self, video: &Video, index: usize) {
        let mut new_index = index;
        if let Some(old_index) = self.find(video) {
            let video = self.playlist.remove(old_index);
            new_index = new_index.min(self.playlist.len());
            self.playlist.insert(new_index, video);
        } else {
            new_index = new_index.min(self.playlist.len());
            self.playlist.insert(new_index, video.clone());
        }
    }

    pub fn move_range(&mut self, range: Range<usize>, mut target_index: usize) {
        let slice = self.playlist.drain(range.clone()).collect_vec();

        let target_adjustment = target_index
            .saturating_sub(range.start)
            .min(range.end - range.start);
        target_index -= target_adjustment;

        let rest = self.playlist.split_off(target_index);
        self.playlist.extend(slice);
        self.playlist.extend(rest);
    }

    pub fn move_indices(&mut self, indices: &[usize], mut target_index: usize) {
        let indices = indices.iter().unique().sorted().copied();
        let mut moved = Vec::default();
        for i in indices.enumerate().map(|(offset, i)| i - offset) {
            moved.push(self.playlist.remove(i));
            if target_index > i {
                target_index -= 1;
            }
        }
        let target_index = target_index.min(self.playlist.len());
        let rest = self.playlist.split_off(target_index);
        self.playlist.extend(moved);
        self.playlist.extend(rest);
    }

    pub fn remove(&mut self, index: usize) {
        if self.playlist.get(index).is_some() {
            self.playlist.remove(index);
        }
    }

    pub fn remove_by_video(&mut self, video: &Video) -> Option<Video> {
        if let Some(index) = self.find(video) {
            return Some(self.playlist.remove(index));
        }
        None
    }

    pub fn push(&mut self, video: Video) {
        if !self.contains(&video) {
            self.playlist.push(video);
        }
    }

    pub fn append(&mut self, videos: impl Iterator<Item = Video>) {
        self.playlist.extend(videos.collect_vec())
    }

    pub fn insert(&mut self, index: usize, video: Video) {
        if !self.contains(&video) {
            self.playlist.insert(index, video)
        }
    }

    pub fn insert_range(&mut self, index: usize, videos: Vec<Video>) {
        for video in videos.into_iter().rev() {
            self.insert(index, video);
        }
    }

    pub fn append_at(&mut self, index: usize, videos: impl Iterator<Item = Video>) {
        let rest = self.playlist.split_off(index);
        let videos = videos.filter(|v| !self.contains(v)).collect_vec();
        self.playlist.extend(videos);
        self.playlist.extend(rest);
    }

    /// Adds `videos` below the video at `after`, in the order given, and at
    /// the end when no video is there: where an added video lands is
    /// `client/ui/DESIGN.md` §7. A video the playlist holds already stays
    /// where it is, and one given twice is added once.
    pub fn add_after(&mut self, videos: impl IntoIterator<Item = Video>, after: Option<usize>) {
        let len = self.playlist.len();
        let index = after.map_or(len, |after| after.saturating_add(1).min(len));
        let mut added: Vec<Video> = Vec::new();
        for video in videos {
            if !self.playlist.contains(&video) && !added.contains(&video) {
                added.push(video);
            }
        }
        self.playlist.splice(index..index, added);
    }

    /// Takes the videos at `range` off the playlist. What of the range lies
    /// beyond the end of the playlist is nothing to take off.
    pub fn remove_at(&mut self, range: impl RangeBounds<usize>) -> Vec<Video> {
        let range = self.within(range);
        self.remove_range(range)
    }

    /// Moves the videos at `range`, in their order, in front of the video
    /// that is at `to` before the move; to the end when `to` is beyond it.
    /// Moved to a place among themselves they stay where they are.
    pub fn move_to(&mut self, range: impl RangeBounds<usize>, to: usize) {
        let range = self.within(range);
        self.move_range(range, to.min(self.playlist.len()));
    }

    /// Takes each of `videos` off the playlist, wherever it is. One the
    /// playlist does not hold is nothing to take off.
    pub fn remove_each(&mut self, videos: &[Video]) {
        self.playlist.retain(|video| !videos.contains(video));
    }

    /// Puts `videos` below the video at `after`, in the order given, and at
    /// the end when no video is there. A video the playlist holds already
    /// is moved there, which [`add_after`](Self::add_after) would leave
    /// where it is; one given twice is put there once.
    ///
    /// `after` counts in the playlist as it is before: of the videos up to
    /// it, those that stay are the ones the placed videos land below.
    pub fn place_after(&mut self, videos: impl IntoIterator<Item = Video>, after: Option<usize>) {
        let mut placed: Vec<Video> = Vec::new();
        for video in videos {
            if !placed.contains(&video) {
                placed.push(video);
            }
        }
        let len = self.playlist.len();
        let upto = after.map_or(len, |after| after.saturating_add(1).min(len));
        let stays = |video: &&Video| !placed.contains(video);
        let index = self.playlist[..upto].iter().filter(stays).count();
        self.playlist.retain(|video| !placed.contains(video));
        self.playlist.splice(index..index, placed);
    }

    /// Turns the order of the videos at `range` around. What of the range
    /// lies beyond the end of the playlist is nothing to turn.
    pub fn reverse_at(&mut self, range: impl RangeBounds<usize>) {
        let range = self.within(range);
        self.playlist[range].reverse();
    }

    /// What of `range` the playlist holds.
    fn within(&self, range: impl RangeBounds<usize>) -> Range<usize> {
        let len = self.playlist.len();
        let start = match range.start_bound() {
            Bound::Included(&start) => start,
            Bound::Excluded(&start) => start.saturating_add(1),
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(&end) => end.saturating_add(1),
            Bound::Excluded(&end) => end,
            Bound::Unbounded => len,
        };
        let start = start.min(len);
        start..end.clamp(start, len)
    }

    pub fn remove_range<R: RangeBounds<usize>>(&mut self, range: R) -> Vec<Video> {
        self.playlist.drain(range).collect_vec()
    }

    pub fn reverse_range<R: SliceIndex<[Video], Output = [Video]>>(&mut self, range: R) {
        self.playlist[range].reverse();
    }

    pub fn contains(&mut self, video: &Video) -> bool {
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
        playlist.add_after(videos(["x", "y"]), Some(0));
        assert_eq!(names(&playlist), ["a", "x", "y", "b", "c"]);

        playlist.add_after(videos(["z"]), Some(4));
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
        playlist.add_after(videos(["x"]), Some(7));
        assert_eq!(names(&playlist), ["a", "b", "x"]);

        playlist.add_after(videos(["y"]), Some(usize::MAX));
        assert_eq!(names(&playlist), ["a", "b", "x", "y"]);
    }

    #[test]
    fn a_video_is_in_the_playlist_once_however_often_it_is_added() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.add_after(videos(["c", "x", "a", "x"]), Some(0));
        assert_eq!(names(&playlist), ["a", "x", "b", "c"]);
    }

    #[test]
    fn videos_are_removed_by_where_they_are() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        assert_eq!(playlist.remove_at(1..=2), videos(["b", "c"]));
        assert_eq!(names(&playlist), ["a", "d"]);

        assert_eq!(playlist.remove_at(1..2), videos(["d"]));
        assert_eq!(names(&playlist), ["a"]);
    }

    #[test]
    fn removing_beyond_the_end_removes_what_is_there() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        assert_eq!(playlist.remove_at(2..9), videos(["c"]));
        assert_eq!(playlist.remove_at(5..=7), videos([]));
        assert_eq!(playlist.remove_at(..=usize::MAX), videos(["a", "b"]));
        assert!(playlist.is_empty());
        assert_eq!(playlist.remove_at(..), videos([]));
    }

    #[test]
    fn videos_move_in_front_of_the_one_at_the_target() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d", "e"]);
        playlist.move_to(0..=1, 4);
        assert_eq!(names(&playlist), ["c", "d", "a", "b", "e"]);

        playlist.move_to(2..4, 0);
        assert_eq!(names(&playlist), ["a", "b", "c", "d", "e"]);

        playlist.move_to(1..=1, 5);
        assert_eq!(names(&playlist), ["a", "c", "d", "e", "b"]);
    }

    #[test]
    fn videos_moved_among_themselves_or_nowhere_stay() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        for to in 1..=3 {
            playlist.move_to(1..=2, to);
            assert_eq!(names(&playlist), ["a", "b", "c", "d"], "to {to}");
        }
        playlist.move_to(7..9, 0);
        assert_eq!(names(&playlist), ["a", "b", "c", "d"]);
    }

    #[test]
    fn a_move_beyond_the_end_ends_at_the_end() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.move_to(0..1, 99);
        assert_eq!(names(&playlist), ["b", "c", "a"]);

        playlist.move_to(1..99, 0);
        assert_eq!(names(&playlist), ["c", "a", "b"]);
    }

    #[test]
    fn videos_are_removed_by_what_they_are() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        playlist.remove_each(&videos(["d", "b", "x"]));
        assert_eq!(names(&playlist), ["a", "c"]);

        playlist.remove_each(&[]);
        assert_eq!(names(&playlist), ["a", "c"]);
    }

    #[test]
    fn placed_videos_land_below_the_selected_one_wherever_they_were() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        // one from behind, one that is new, one from in front
        playlist.place_after(videos(["d", "x", "a"]), Some(1));
        assert_eq!(names(&playlist), ["b", "d", "x", "a", "c"]);

        // below itself: it stays
        playlist.place_after(videos(["x"]), Some(2));
        assert_eq!(names(&playlist), ["b", "d", "x", "a", "c"]);

        // the selected one is placed as well: below what stays in front
        playlist.place_after(videos(["d", "c"]), Some(1));
        assert_eq!(names(&playlist), ["b", "d", "c", "x", "a"]);
    }

    #[test]
    fn placed_videos_land_at_the_end_with_nothing_selected() {
        let mut playlist = Playlist::from_iter(["a", "b", "c"]);
        playlist.place_after(videos(["a", "x", "a"]), None);
        assert_eq!(names(&playlist), ["b", "c", "a", "x"]);

        playlist.place_after(videos(["b"]), Some(9));
        assert_eq!(names(&playlist), ["c", "a", "x", "b"]);

        let mut empty = Playlist::default();
        empty.place_after(videos(["x", "y"]), Some(0));
        assert_eq!(names(&empty), ["x", "y"]);
    }

    #[test]
    fn a_selection_is_turned_around_where_it_is() {
        let mut playlist = Playlist::from_iter(["a", "b", "c", "d"]);
        playlist.reverse_at(1..=2);
        assert_eq!(names(&playlist), ["a", "c", "b", "d"]);

        playlist.reverse_at(2..9);
        assert_eq!(names(&playlist), ["a", "c", "d", "b"]);

        playlist.reverse_at(7..=8);
        playlist.reverse_at(1..=1);
        assert_eq!(names(&playlist), ["a", "c", "d", "b"]);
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
    fn test_remove_from_playlist() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        assert_eq!(playlist.len(), 2);

        playlist.remove(0);
        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist.get(0), Some(&video2));
    }

    #[test]
    fn test_remove_by_video() {
        let mut playlist = Playlist::default();
        let video_url1 = "https://www.example.com/video1.mp4";
        let video_url2 = "https://www.example.com/video2.mp4";

        playlist.push(Video::from(video_url1));
        playlist.push(Video::from(video_url2));

        let removed = playlist.remove_by_video(&Video::from(video_url1));

        assert_eq!(playlist.len(), 1);
        assert_eq!(removed, Some(Video::from(video_url1)));
        assert_eq!(playlist.get(0), Some(&Video::from(video_url2)));
    }

    #[test]
    fn test_remove_by_video_none() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");

        playlist.push(video1.clone());
        assert_eq!(playlist.len(), 1);

        // Attempt to remove Video 2, which is not in the playlist.
        let removed_video = playlist.remove_by_video(&video2);

        // Verify that the playlist remains unchanged.
        assert_eq!(playlist.len(), 1);
        assert_eq!(playlist.get(0), Some(&video1));

        // Verify that the remove_by_video method returns None.
        assert_eq!(removed_video, None);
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
    fn test_move_video_within_playlist() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video3.clone());

        // Move video2 to the beginning
        playlist.move_video(&video2, 0);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video3));
    }

    #[test]
    fn test_move_video_within_playlist_back() {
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

        // Move video2 to the beginning
        playlist.move_video(&video2, 3);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video4));
        assert_eq!(playlist.get(3), Some(&video2));
        assert_eq!(playlist.get(4), Some(&video5));
    }

    #[test]
    fn test_move_video() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video3.clone());

        // Move Video 2 to the beginning.
        playlist.move_video(&video2, 0);

        // Verify the order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video3));
    }

    #[test]
    fn test_remove_range() {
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

        // Remove the range from index 1 to 3 (inclusive).
        playlist.remove_range(1..=3);

        // Verify the resulting playlist.
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video5));
    }

    #[test]
    fn test_edge_cases() {
        let mut empty_playlist = Playlist::default();
        // Removing from an empty playlist should not panic.
        empty_playlist.remove(0);

        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        // Moving in an empty playlist should not panic.
        playlist.move_video(&video1, 0);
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
        playlist.remove(0);

        // Verify that the cloned playlist remains unchanged.
        assert_eq!(cloned_playlist.len(), 2);
        assert_eq!(cloned_playlist.get(0), Some(&video1));
        assert_eq!(cloned_playlist.get(1), Some(&video2));
    }

    #[test]
    fn test_move_video_new_index_greater_than_old_index() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");

        playlist.push(video1.clone());
        playlist.push(video2.clone());
        playlist.push(video3.clone());

        // Move Video 2 to a new index greater than its old index.
        playlist.move_video(&video2, 2);

        // Verify that Video 2 and 3 are in the correct position.
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video2));
    }

    #[test]
    fn test_insert_into_playlist() {
        let mut playlist = Playlist::default();
        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");
        let video3 = Video::from("Video 3");

        playlist.push(video1.clone());
        playlist.push(video3.clone());

        // Insert Video 2 at index 1.
        playlist.insert(1, video2.clone());

        // Verify the resulting playlist.
        assert_eq!(playlist.len(), 3);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
    }

    #[test]
    fn test_move_first_element_to_right_and_back() {
        let mut playlist = Playlist::default();

        // Initialize the playlist with 5 elements.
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

        // Verify the initial order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        // Move the first element (Video 1) one by one to the right.
        playlist.move_video(&video1, 1);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 2);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video1));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 3);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video4));
        assert_eq!(playlist.get(3), Some(&video1));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 4);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video4));
        assert_eq!(playlist.get(3), Some(&video5));
        assert_eq!(playlist.get(4), Some(&video1));

        // Move the first element (Video 1) one by one back to the left.
        playlist.move_video(&video1, 3);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video4));
        assert_eq!(playlist.get(3), Some(&video1));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 2);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video3));
        assert_eq!(playlist.get(2), Some(&video1));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 1);
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_video(&video1, 0);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));
    }

    #[test]
    fn test_move_first_two_elements_together() {
        let mut playlist = Playlist::default();

        // Initialize the playlist with 5 elements.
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

        // Verify the initial order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        // Move the first two elements together one step after another to the right.
        playlist.move_range(0..2, 3); // Move Video 1 and Video 2 to index 4.
        assert_eq!(playlist.get(0), Some(&video3));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video2));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_range(1..3, 4); // Move Video 1 and Video 2 to index 4.
        assert_eq!(playlist.get(0), Some(&video3));
        assert_eq!(playlist.get(1), Some(&video4));
        assert_eq!(playlist.get(2), Some(&video1));
        assert_eq!(playlist.get(3), Some(&video2));
        assert_eq!(playlist.get(4), Some(&video5));

        // Move the first two elements together one step after another back to the front.
        playlist.move_range(2..4, 1); // Move Video 1 and Video 2 to index 1.
        assert_eq!(playlist.get(0), Some(&video3));
        assert_eq!(playlist.get(1), Some(&video1));
        assert_eq!(playlist.get(2), Some(&video2));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        playlist.move_range(1..3, 0); // Move Video 1 and Video 2 to index 0.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));
    }

    #[test]
    fn test_move_all() {
        let mut playlist = Playlist::default();

        let video1 = Video::from("Video 1");
        let video2 = Video::from("Video 2");

        playlist.push(video1.clone());
        playlist.push(video2.clone());

        // Verify the initial order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));

        playlist.move_range(0..2, 1);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
    }

    #[test]
    fn test_move_indices() {
        let mut playlist = Playlist::default();

        // Initialize the playlist with 5 elements.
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

        // Verify the initial order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        // Define the indices to be moved.
        let indices_to_move = vec![1, 3];

        // Move the specified indices to index 0.
        playlist.move_indices(&indices_to_move, 0);

        // Verify the new order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video4));
        assert_eq!(playlist.get(2), Some(&video1));
        assert_eq!(playlist.get(3), Some(&video3));
        assert_eq!(playlist.get(4), Some(&video5));
    }

    #[test]
    fn test_move_indices_to_back() {
        let mut playlist = Playlist::default();

        // Initialize the playlist with 5 elements.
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

        // Verify the initial order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
        assert_eq!(playlist.get(2), Some(&video3));
        assert_eq!(playlist.get(3), Some(&video4));
        assert_eq!(playlist.get(4), Some(&video5));

        // Define the indices to be moved to the back.
        let indices_to_move = vec![0, 2, 4];

        // Move the specified indices to the back.
        playlist.move_indices(&indices_to_move, playlist.len());

        // Verify the new order of videos in the playlist.
        assert_eq!(playlist.get(0), Some(&video2));
        assert_eq!(playlist.get(1), Some(&video4));
        assert_eq!(playlist.get(2), Some(&video1));
        assert_eq!(playlist.get(3), Some(&video3));
        assert_eq!(playlist.get(4), Some(&video5));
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

        // Attempt to insert Video 2 again at index 0.
        playlist.insert(0, video2.clone());

        // Verify that the duplicate Video 1 is not inserted.
        assert_eq!(playlist.len(), 2);
        assert_eq!(playlist.get(0), Some(&video1));
        assert_eq!(playlist.get(1), Some(&video2));
    }
}
