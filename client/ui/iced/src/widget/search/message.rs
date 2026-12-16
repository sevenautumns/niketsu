//! What a search is told that an [`Action`](niketsu_core::ui::Action)
//! cannot say: what is typed, which time span is picked, which row was
//! clicked, what it found.

use std::time::SystemTime;

use iced::Task;
use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::FuzzySearchable;
use niketsu_core::playlist::Video;
use niketsu_core::playlist::file::PlaylistBrowser;
use niketsu_core::ui::{Timespan, recently_added};
use niketsu_core::util::FuzzyResult;

use super::{Found, Search};
use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;
use crate::widget::operation::reveal;

/// Looks through what `search` looks through, for what it is narrowed
/// down to: its query, or the time span of the recently added videos. A
/// search for a name reports back with a [`SearchFinished`] once it is
/// through; the recently added videos are shown at once, as of now, and
/// so are the saved playlists, which the window has read.
pub fn search(search: Search, model: &mut ViewModel) -> Task<Message> {
    let query = model.search(search).query.clone();
    let asked = model.search_mut(search).ask();
    let finished = move |results| -> Message {
        SearchFinished {
            search,
            asked,
            results,
        }
        .into()
    };
    match search {
        Search::Library => {
            let found = model
                .model
                .file_database
                .get_inner_arc()
                .fuzzy_search(query);
            let video = |file: FileEntry| Video::from(&file.file_name_arc());
            Task::perform(found, move |found| finished(videos(found, video)))
        }
        Search::Playlist => {
            let found = model.model.playlist.get_inner_arc().fuzzy_search(query);
            Task::perform(found, move |found| finished(videos(found, |video| video)))
        }
        // core picks them out, and nothing of their names is matched
        Search::Recent => {
            let library = model.model.file_database.get_inner_arc();
            let timespan = model.search(search).timespan;
            let recent = recently_added(&library, timespan, SystemTime::now());
            let found = recent
                .into_iter()
                .map(|video| Found::video(video, Vec::new()));
            model.search_mut(search).show(found.collect());
            reveal(search.list())
        }
        // a row is a playlist, by the name core lists it under
        Search::Saved => {
            let found = model.saved_playlists.fuzzy_search(&query);
            let found = found.into_iter().map(|found| Found {
                name: found.entry.title(),
                hits: found.hits,
                videos: found.entry.videos(),
            });
            model.search_mut(search).show(found.collect());
            reveal(search.list())
        }
    }
}

/// What was found, as the videos a search shows: all that core gives,
/// which says how many that are at most.
fn videos<T: Clone>(found: Vec<FuzzyResult<T>>, video: impl Fn(T) -> Video) -> Vec<Found> {
    let found = found.into_iter();
    found
        .map(|found| Found::video(video(found.entry), found.hits))
        .collect()
}

/// The query of a search was typed into.
#[derive(Debug, Clone)]
pub struct Query {
    pub search: Search,
    pub query: String,
}

impl MessageHandler for Query {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.search_mut(self.search).query = self.query;
        search(self.search, model)
    }
}

/// A time span was picked for the recently added videos, which are then
/// those of that span.
#[derive(Debug, Clone, Copy)]
pub struct TimespanChange(pub Timespan);

impl MessageHandler for TimespanChange {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.search_mut(Search::Recent).timespan = self.0;
        search(Search::Recent, model)
    }
}

/// A found video was clicked: the first click puts the cursor on it, a
/// second one soon after does with it what the search is for. Where several
/// can be selected, a click with Shift held selects the videos from the one
/// under the cursor to it.
#[derive(Debug, Clone)]
pub struct Click {
    pub search: Search,
    pub index: usize,
}

impl MessageHandler for Click {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let extend = model.selects_several && self.search.selects_several();
        match model.search_mut(self.search).click(self.index, extend) {
            true => self.search.action().handle(model),
            false => Task::none(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchFinished {
    pub search: Search,
    /// Which asking of the search this answers (see [`SearchState::ask`](super::SearchState::ask)).
    pub asked: u64,
    pub results: Vec<Found>,
}

impl MessageHandler for SearchFinished {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let state = model.search_mut(self.search);
        // the search was asked again since, for other words or for the same
        // ones of a list that changed: only the answer to the last asking
        // is shown, whichever finishes first
        if self.asked != state.asked {
            return Task::none();
        }
        state.show(self.results);
        // the cursor stays on its row, which the new list may show elsewhere
        reveal(self.search.list())
    }
}

/// The saved playlists were read: niketsu reads them as it starts and as
/// their list opens. A search of them that is open looks through them.
#[derive(Debug, Clone)]
pub struct SavedPlaylistsRead(pub PlaylistBrowser);

impl MessageHandler for SavedPlaylistsRead {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.saved_playlists = self.0;
        match model.search(Search::Saved).is_active() {
            true => search(Search::Saved, model),
            false => Task::none(),
        }
    }
}
