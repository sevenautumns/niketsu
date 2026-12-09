//! What a search is told that an [`Action`](niketsu_core::ui::Action)
//! cannot say: what is typed, which row was clicked, what it found.

use iced::Task;
use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::FuzzySearchable;
use niketsu_core::playlist::Video;
use niketsu_core::ui::UiModel;
use niketsu_core::util::FuzzyResult;

use super::Search;
use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;
use crate::widget::operation::reveal;

/// How many found videos a search shows at most.
const SHOWN: usize = 100;

/// Searches for `query` where `search` looks, and reports back with a
/// [`SearchFinished`] once it is through.
pub fn search(search: Search, query: String, model: &UiModel) -> Task<Message> {
    let asked = query.clone();
    let finished = move |results| -> Message {
        SearchFinished {
            search,
            query: asked,
            results,
        }
        .into()
    };
    match search {
        Search::Library => {
            let found = model.file_database.get_inner_arc().fuzzy_search(query);
            let video = |file: FileEntry| Video::from(&file.file_name_arc());
            Task::perform(found, move |found| finished(shown(found, video)))
        }
        Search::Playlist => {
            let found = model.playlist.get_inner_arc().fuzzy_search(query);
            Task::perform(found, move |found| finished(shown(found, |video| video)))
        }
    }
}

/// The first of what was found, as the videos a search shows.
fn shown<T: Clone>(
    found: Vec<FuzzyResult<T>>,
    video: impl Fn(T) -> Video,
) -> Vec<FuzzyResult<Video>> {
    let first = found.into_iter().take(SHOWN);
    first
        .map(|found| FuzzyResult {
            score: found.score,
            hits: found.hits,
            entry: video(found.entry),
        })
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
        model.search_mut(self.search).query.clone_from(&self.query);
        search(self.search, self.query, &model.model)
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
    pub query: String,
    pub results: Vec<FuzzyResult<Video>>,
}

impl MessageHandler for SearchFinished {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let state = model.search_mut(self.search);
        // A newer query may have started in the meantime; drop stale results.
        if self.query != state.query {
            return Task::none();
        }
        state.show(self.results);
        // the cursor stays on its row, which the new list may show elsewhere
        reveal(self.search.list())
    }
}
