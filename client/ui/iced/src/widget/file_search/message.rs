//! What the search of the library is told that an
//! [`Action`](niketsu_core::ui::Action) cannot say: what is typed, which
//! row was clicked, what a search found.

use iced::Task;
use niketsu_core::file_database::FileEntry;
use niketsu_core::ui::{Action, UiModel};
use niketsu_core::util::FuzzyResult;

use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

/// How many found videos the search shows at most.
const SHOWN: usize = 100;

/// Searches the library for `query`, and reports back with a
/// [`SearchFinished`] once it is through.
pub fn search(query: String, model: &UiModel) -> Task<Message> {
    let search = model
        .file_database
        .get_inner_arc()
        .fuzzy_search(query.clone());
    Task::perform(search, move |results| {
        SearchFinished {
            query: query.clone(),
            results,
        }
        .into()
    })
}

/// The query was typed into.
#[derive(Debug, Clone)]
pub struct Query {
    pub query: String,
}

impl MessageHandler for Query {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.file_search_widget_state.query.clone_from(&self.query);
        search(self.query, &model.model)
    }
}

/// A found video was clicked: the first click picks it, a second one soon
/// after adds it to the playlist. With Shift held a click selects the
/// videos from the picked one to it.
#[derive(Debug, Clone)]
pub struct Click {
    pub index: usize,
}

impl MessageHandler for Click {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let extend = model.selects_several;
        match model.file_search_widget_state.click(self.index, extend) {
            true => Action::AddToPlaylist.handle(model),
            false => Task::none(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchFinished {
    pub query: String,
    pub results: Vec<FuzzyResult<FileEntry>>,
}

impl MessageHandler for SearchFinished {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let state = &mut model.file_search_widget_state;
        // A newer query may have started in the meantime; drop stale results.
        if self.query == state.query {
            state.show(self.results.into_iter().take(SHOWN).collect());
        }
        Task::none()
    }
}
