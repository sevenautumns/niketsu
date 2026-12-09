use std::time::Instant;

use iced::widget::text::Span;
use iced::widget::{Button, Column, Container, Id, Row, Scrollable, TextInput, rich_text, span};
use iced::{Element, Length};
use itertools::Itertools;
use niketsu_core::file_database::FileEntry;
use niketsu_core::playlist::Video;
use niketsu_core::ui::{Action, Selection, TextField};
use niketsu_core::util::FuzzyResult;

use self::message::{Click, Query};
use crate::message::Message;
use crate::styling::{self, space as gap};
use crate::widget::playlist::MAX_DOUBLE_CLICK_INTERVAL;

pub mod message;

pub fn open_button() -> Element<'static, Message> {
    Button::new(Action::SearchLibrary.label())
        .on_press(Action::SearchLibrary.into())
        .style(styling::plain)
        .into()
}

/// The name of a found video, with what the search matched underlined.
fn name(found: &FuzzyResult<FileEntry>) -> Vec<Span<'_, String>> {
    found
        .entry
        .file_name()
        .chars()
        .enumerate()
        .chunk_by(|(i, _)| found.hits.contains(i))
        .into_iter()
        .map(|(matched, chars)| span(String::from_iter(chars.map(|(_, c)| c))).underline(matched))
        .collect()
}

pub fn view(state: &FileSearchWidgetState) -> Element<'_, Message> {
    let mut results = vec![];
    for (index, found) in state.results.iter().enumerate() {
        let picked = state.selection.contains(index);
        // TODO add modified date
        results.push(
            Button::new(rich_text(name(found)).width(Length::Fill))
                .padding(gap::XS)
                .width(Length::Fill)
                .on_press(Click { index }.into())
                .style(styling::list_row(picked))
                .into(),
        );
    }
    let results = Column::with_children(results)
        .spacing(gap::XS)
        .width(Length::Fill);
    let input = TextInput::new(TextField::LibrarySearch.placeholder(), &state.query)
        .on_input(|query| Query { query }.into())
        .on_submit(Action::AddToPlaylist.into())
        .id(Id::new(QUERY))
        .width(Length::Fill);
    // the found videos under the cursor and selected with it are added
    let add = state.has_selected().then(|| Action::AddToPlaylist.into());
    let add_button = Button::new(Action::AddToPlaylist.label())
        .on_press_maybe(add)
        .style(styling::primary);
    let close_button = Button::new(Action::Back.label())
        .on_press(Action::Back.into())
        .style(styling::plain);
    let top_row = Row::new()
        .push(input)
        .push(add_button)
        .push(close_button)
        .spacing(gap::S);
    let mut base = Column::new().push(top_row).spacing(gap::S);
    if !state.results.is_empty() {
        // TODO scroll with selection
        base = base.push(Scrollable::new(results).id(Id::new(FOUND)));
    }

    Container::new(base)
        .style(styling::modal)
        .padding(gap::M)
        .into()
}

/// The id of the field the search is typed into.
pub const QUERY: &str = "library_search_query";
/// The id of what the found videos scroll in.
const FOUND: &str = "search";

#[derive(Debug, Default)]
pub struct FileSearchWidgetState {
    query: String,
    results: Vec<FuzzyResult<FileEntry>>,
    /// The found videos that are added: the one under the cursor, and
    /// those taken in with it.
    selection: Selection,
    last_click: Option<Instant>,
    active: bool,
}

impl FileSearchWidgetState {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn open(&mut self) {
        self.active = true;
    }

    pub fn close(&mut self) {
        self.active = false;
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// What the search found. The cursor stays where it was, on a row the
    /// new list has, and what was selected with it is selected no more.
    pub fn show(&mut self, results: Vec<FuzzyResult<FileEntry>>) {
        let cursor = self.selection.cursor().unwrap_or_default();
        self.selection.move_to(cursor.checked_rem(results.len()));
        self.results = results;
    }

    /// The found videos that are selected, in the order they were found.
    pub fn selected(&self) -> Vec<Video> {
        let rows = self.selection.rows(self.results.len());
        let found = rows.and_then(|rows| self.results.get(rows));
        let videos = found.into_iter().flatten();
        videos
            .map(|found| Video::from(&found.entry.file_name_arc()))
            .collect()
    }

    fn has_selected(&self) -> bool {
        self.selection.rows(self.results.len()).is_some()
    }

    /// Moves the cursor up by one, and from the first to the last.
    pub fn up(&mut self) {
        self.selection.up(self.results.len());
        self.last_click = None;
    }

    /// Moves the cursor down by one, and from the last to the first.
    pub fn down(&mut self) {
        self.selection.down(self.results.len());
        self.last_click = None;
    }

    /// Takes the found video below the selected ones in as well.
    pub fn extend(&mut self) {
        self.selection.extend(self.results.len());
        self.last_click = None;
    }

    /// A found video was clicked. That puts the cursor on it; with
    /// `extend` it selects the videos from the one under the cursor to it.
    ///
    /// Says whether this is the second click on the one selected video
    /// soon after the first: that adds it.
    pub fn click(&mut self, index: usize, extend: bool) -> bool {
        let soon = self
            .last_click
            .is_some_and(|click| click.elapsed() < MAX_DOUBLE_CLICK_INTERVAL);
        self.last_click = None;
        if extend {
            self.selection.extend_to(index);
            return false;
        }
        if soon && self.selection == Selection::at(index) {
            return true;
        }
        self.selection = Selection::at(index);
        self.last_click = Some(Instant::now());
        false
    }
}
