use std::time::Instant;

use iced::widget::text::Span;
use iced::widget::{Button, Column, Container, Id, Row, Scrollable, TextInput, rich_text, span};
use iced::{Element, Length};
use itertools::Itertools;
use niketsu_core::file_database::FileEntry;
use niketsu_core::playlist::Video;
use niketsu_core::ui::{Action, TextField};
use niketsu_core::util::FuzzyResult;

use self::message::{Click, Query};
use crate::message::Message;
use crate::styling::{self, space as gap};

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
        let picked = index == state.cursor_index;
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
    let close_button = Button::new(Action::Back.label())
        .on_press(Action::Back.into())
        .style(styling::plain);
    let top_row = Row::new().push(input).push(close_button).spacing(gap::S);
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
    cursor_index: usize,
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

    /// The found video the cursor is on.
    pub fn under_cursor(&self) -> Option<Video> {
        let found = self.results.get(self.cursor_index)?;
        Some(Video::from(&found.entry.file_name_arc()))
    }

    /// Moves the cursor up by one, and from the first to the last.
    pub fn up(&mut self) {
        self.step(self.results.len().saturating_sub(1));
    }

    /// Moves the cursor down by one, and from the last to the first.
    pub fn down(&mut self) {
        self.step(1);
    }

    fn step(&mut self, by: usize) {
        if let Some(index) = (self.cursor_index + by).checked_rem(self.results.len()) {
            self.cursor_index = index;
            self.last_click = None;
        }
    }
}
