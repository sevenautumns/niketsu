//! The room's playlist as it was after each of its changes, which every
//! user can step back and forth along. The authority records each change
//! and steps the history; a follower keeps the entries its host publishes,
//! so that the history goes on if it becomes the host.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::playlist::Playlist;

/// How many playlists a history keeps, the current one included. The
/// oldest is dropped once there are more.
pub const PLAYLIST_CHANGES_KEPT: usize = 500;

/// Where a history is: whether there is a change to undo, and one to redo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct HistorySteps {
    pub undo: bool,
    pub redo: bool,
}

/// One playlist of the history, under the number its authority gave it.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    number: u64,
    playlist: Playlist,
}

/// A line of playlists with a place in it. A change after an undo drops
/// what could have been redone.
#[derive(Debug, Clone)]
pub struct History {
    entries: VecDeque<Entry>,
    /// The index of the current playlist in `entries`.
    at: usize,
    /// The number the next recorded playlist gets.
    next: u64,
}

impl Default for History {
    fn default() -> Self {
        Self::new(Playlist::default())
    }
}

impl History {
    /// A history that holds `playlist` alone.
    pub fn new(playlist: Playlist) -> Self {
        Self::seeded(0, playlist)
    }

    /// The history of a follower, from the first playlist its host
    /// published, as its entry `number`.
    pub fn seeded(number: u64, playlist: Playlist) -> Self {
        Self {
            entries: VecDeque::from([Entry { number, playlist }]),
            at: 0,
            next: number + 1,
        }
    }

    /// Starts over from `playlist`, numbering on, so that a number already
    /// published is not given to another playlist.
    pub fn restart(&mut self, playlist: Playlist) {
        let number = self.next;
        self.entries = VecDeque::from([Entry { number, playlist }]);
        self.at = 0;
        self.next = number + 1;
    }

    /// The number of the current playlist, which the host publishes with
    /// the room's state.
    pub fn number(&self) -> u64 {
        self.entries[self.at].number
    }

    pub fn steps(&self) -> HistorySteps {
        HistorySteps {
            undo: self.at > 0,
            redo: self.at + 1 < self.entries.len(),
        }
    }

    /// The playlist changed to `playlist`. Nothing is recorded when it is
    /// the current one.
    pub fn record(&mut self, playlist: &Playlist) {
        if self.entries[self.at].playlist == *playlist {
            return;
        }
        let number = self.next;
        self.push(number, playlist.clone());
    }

    /// Goes back to the playlist before the current one, if there is one.
    pub fn undo(&mut self) -> Option<&Playlist> {
        self.at = self.at.checked_sub(1)?;
        Some(&self.entries[self.at].playlist)
    }

    /// Goes forth to the playlist an undo left, if there is one.
    pub fn redo(&mut self) -> Option<&Playlist> {
        if self.at + 1 >= self.entries.len() {
            return None;
        }
        self.at += 1;
        Some(&self.entries[self.at].playlist)
    }

    /// The host published `playlist` as its entry `number`. An entry this
    /// history holds is a step to it; any other is a change after the
    /// current one. Entries the host published while this core was not
    /// listening are missing, so the history of a follower can be shorter
    /// than its host's, never different.
    pub fn follow(&mut self, number: u64, playlist: &Playlist) {
        match self.entries.iter().position(|e| e.number == number) {
            Some(index) => {
                self.at = index;
                self.entries[index].playlist = playlist.clone();
            }
            None => self.push(number, playlist.clone()),
        }
    }

    fn push(&mut self, number: u64, playlist: Playlist) {
        self.entries.truncate(self.at + 1);
        self.entries.push_back(Entry { number, playlist });
        if self.entries.len() > PLAYLIST_CHANGES_KEPT {
            self.entries.pop_front();
        }
        self.at = self.entries.len() - 1;
        self.next = self.next.max(number + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(videos: &[&str]) -> Playlist {
        videos.iter().copied().collect()
    }

    fn steps(undo: bool, redo: bool) -> HistorySteps {
        HistorySteps { undo, redo }
    }

    #[test]
    fn a_new_history_has_nothing_to_undo_or_redo() {
        let history = History::default();
        assert_eq!(history.steps(), steps(false, false));
    }

    #[test]
    fn undo_and_redo_step_along_the_changes() {
        let mut history = History::default();
        history.record(&playlist(&["a"]));
        history.record(&playlist(&["a", "b"]));
        assert_eq!(history.steps(), steps(true, false));

        assert_eq!(history.undo(), Some(&playlist(&["a"])));
        assert_eq!(history.undo(), Some(&playlist(&[])));
        assert_eq!(history.undo(), None);
        assert_eq!(history.steps(), steps(false, true));

        assert_eq!(history.redo(), Some(&playlist(&["a"])));
        assert_eq!(history.redo(), Some(&playlist(&["a", "b"])));
        assert_eq!(history.redo(), None);
    }

    #[test]
    fn a_change_after_an_undo_drops_what_could_be_redone() {
        let mut history = History::default();
        history.record(&playlist(&["a"]));
        history.record(&playlist(&["a", "b"]));
        history.undo();

        history.record(&playlist(&["a", "c"]));

        assert_eq!(history.steps(), steps(true, false));
        assert_eq!(history.undo(), Some(&playlist(&["a"])));
    }

    #[test]
    fn the_same_playlist_again_is_no_change() {
        let mut history = History::default();
        history.record(&playlist(&["a"]));
        let number = history.number();

        history.record(&playlist(&["a"]));

        assert_eq!(history.number(), number);
        assert_eq!(history.undo(), Some(&playlist(&[])));
    }

    #[test]
    fn the_oldest_change_goes_once_the_history_is_full() {
        let mut history = History::default();
        let name = |n: usize| n.to_string();
        for n in 1..=PLAYLIST_CHANGES_KEPT {
            history.record(&playlist(&[&name(n)]));
        }

        let mut undone = 0;
        let mut oldest = None;
        while let Some(playlist) = history.undo() {
            undone += 1;
            oldest = Some(playlist.clone());
        }

        assert_eq!(undone, PLAYLIST_CHANGES_KEPT - 1);
        assert_eq!(oldest, Some(playlist(&["1"])), "the empty start is gone");
    }

    #[test]
    fn every_playlist_has_a_number_of_its_own() {
        let mut history = History::default();
        history.record(&playlist(&["a"]));
        let a = history.number();
        history.undo();
        history.record(&playlist(&["b"]));

        assert_ne!(history.number(), a, "b is not a");

        history.restart(playlist(&["c"]));
        assert_ne!(history.number(), a);
        assert_eq!(history.steps(), steps(false, false));
    }

    #[test]
    fn a_follower_keeps_what_its_host_published_and_steps_with_it() {
        let mut host = History::default();
        // the follower joins while the host's playlist is empty
        let mut follower = History::seeded(host.number(), playlist(&[]));
        let publish = |host: &History, follower: &mut History, playlist: &Playlist| {
            follower.follow(host.number(), playlist);
        };

        for videos in [&["a"][..], &["a", "b"], &["a", "b", "c"]] {
            host.record(&playlist(videos));
            publish(&host, &mut follower, &playlist(videos));
        }
        let undone = host.undo().cloned().unwrap();
        publish(&host, &mut follower, &undone);

        assert_eq!(follower.steps(), host.steps());
        assert_eq!(follower.redo(), Some(&playlist(&["a", "b", "c"])));
        follower.undo();
        assert_eq!(follower.undo(), Some(&playlist(&["a"])));
    }

    #[test]
    fn a_follower_that_missed_a_change_has_a_shorter_history() {
        let mut host = History::default();
        let mut follower = History::seeded(host.number(), playlist(&[]));

        host.record(&playlist(&["a"]));
        // the state that carried ["a"] was replaced by a newer one
        host.record(&playlist(&["a", "b"]));
        follower.follow(host.number(), &playlist(&["a", "b"]));

        assert_eq!(follower.undo(), Some(&playlist(&[])));
    }

    #[test]
    fn a_follower_that_becomes_the_host_numbers_on() {
        let mut follower = History::seeded(3, playlist(&[]));
        follower.follow(7, &playlist(&["a"]));
        let seven = follower.number();

        follower.record(&playlist(&["a", "b"]));

        assert_eq!(seven, 7);
        assert!(follower.number() > 7);
    }
}
