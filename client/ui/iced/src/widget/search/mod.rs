//! A search of the window: a field its query is typed into, and below it
//! the videos it found, with the cursor on one of them. The library and the
//! playlist are searched in the same modal; a [`Search`] says where the
//! videos come from and what is done with a found one. The recently added
//! videos are a search of the library as well, by when a video came and
//! not by its name: in place of the field they have their time span.

use std::time::Instant;

use iced::widget::text::Span;
use iced::widget::{
    Button, Column, Container, Id, Row, Scrollable, Text, TextInput, pick_list, rich_text, span,
};
use iced::{Alignment, Element, Length};
use itertools::Itertools;
use niketsu_core::fuzzy::FOUND_AT_MOST;
use niketsu_core::playlist::Video;
use niketsu_core::ui::{
    Action, RECENTLY_ADDED_AT_MOST, Selection, TextField, Timespan, cut_off_note,
};
use niketsu_core::util::FuzzyResult;

use self::message::{Click, Query, TimespanChange};
use crate::message::Message;
use crate::styling::{self, space as gap};
use crate::widget::Heading;
use crate::widget::operation::List;
use crate::widget::playlist::MAX_DOUBLE_CLICK_INTERVAL;

pub mod message;

/// What is searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// The library, for videos to add to the playlist.
    Library,
    /// The playlist, for a video to go to.
    Playlist,
    /// The library, for the videos that came into it lately, to add to
    /// the playlist.
    Recent,
}

impl Search {
    /// The action that opens the search.
    pub const fn opens(self) -> Action {
        match self {
            Search::Library => Action::SearchLibrary,
            Search::Playlist => Action::SearchPlaylist,
            Search::Recent => Action::ShowRecentlyAdded,
        }
    }

    /// What is done with what was found, by the primary button of the
    /// search, by Enter and by a second click on a found video.
    pub const fn action(self) -> Action {
        match self {
            Search::Library | Search::Recent => Action::AddToPlaylist,
            Search::Playlist => Action::GoToVideo,
        }
    }

    /// Whether several found videos can be selected. Several are added
    /// together; the playlist goes to one.
    pub const fn selects_several(self) -> bool {
        match self {
            Search::Library | Search::Recent => true,
            Search::Playlist => false,
        }
    }

    /// The field the search is typed into, where it looks for a name. The
    /// recently added videos have none: a time span is picked for them.
    const fn field(self) -> Option<TextField> {
        match self {
            Search::Library => Some(TextField::LibrarySearch),
            Search::Playlist => Some(TextField::PlaylistSearch),
            Search::Recent => None,
        }
    }

    /// The id of the field the search is typed into, where it has one.
    pub const fn query(self) -> Option<&'static str> {
        match self {
            Search::Library => Some("library_search_query"),
            Search::Playlist => Some("playlist_search_query"),
            Search::Recent => None,
        }
    }

    /// How many videos core gives the search at most.
    const fn at_most(self) -> usize {
        match self {
            Search::Library | Search::Playlist => FOUND_AT_MOST,
            Search::Recent => RECENTLY_ADDED_AT_MOST,
        }
    }

    /// The found videos as a list the keys move in.
    pub const fn list(self) -> List {
        match self {
            Search::Library => List {
                scroll: "library_search",
                reached: "library_search_reached",
            },
            Search::Playlist => List {
                scroll: "playlist_search",
                reached: "playlist_search_reached",
            },
            Search::Recent => List {
                scroll: "recently_added",
                reached: "recently_added_reached",
            },
        }
    }
}

pub fn open_button(search: Search) -> Element<'static, Message> {
    Button::new(search.opens().label())
        .on_press(search.opens().into())
        .style(styling::plain)
        .into()
}

/// The name of a found video, with what the search matched underlined.
fn name(found: &FuzzyResult<Video>) -> Vec<Span<'_, String>> {
    found
        .entry
        .as_str()
        .chars()
        .enumerate()
        .chunk_by(|(i, _)| found.hits.contains(i))
        .into_iter()
        .map(|(matched, chars)| span(String::from_iter(chars.map(|(_, c)| c))).underline(matched))
        .collect()
}

pub fn view(search: Search, state: &SearchState) -> Element<'_, Message> {
    let list = search.list();
    let mut results = vec![];
    for (index, found) in state.results.iter().enumerate() {
        let picked = state.selection.contains(index);
        // TODO add modified date
        let row = Button::new(rich_text(name(found)).width(Length::Fill))
            .padding(gap::XS)
            .width(Length::Fill)
            .on_press(Click { search, index }.into())
            .style(styling::list_row(picked));
        // every row has a container, so that no row is another widget
        // when a key reaches it: the reached one is found by its id
        let row = Container::new(row);
        results.push(match state.selection.reach() == Some(index) {
            true => row.id(Id::new(list.reached)).into(),
            false => row.into(),
        });
    }
    let results = Column::with_children(results)
        .spacing(gap::XS)
        .width(Length::Fill);
    // what narrows the videos down: a part of their name that is typed,
    // or for the recently added ones, named as such and counted, their
    // time span at the right, where the TUI has it
    let narrowed_by: Element<'_, Message> = match (search.field(), search.query()) {
        (Some(field), Some(id)) => TextInput::new(field.placeholder(), &state.query)
            .on_input(move |query| Query { search, query }.into())
            .on_submit(search.action().into())
            .id(Id::new(id))
            .width(Length::Fill)
            .into(),
        _ => {
            let timespan = pick_list(Timespan::ALL, Some(state.timespan), |timespan| {
                TimespanChange(timespan).into()
            });
            let heading = Heading::new(search.opens().label()).count(state.results.len());
            Row::new()
                .push(heading.view())
                .push(timespan)
                .spacing(gap::S)
                .align_y(Alignment::Center)
                .into()
        }
    };
    // done with the found videos under the cursor and selected with it
    let act = state.has_selected().then(|| search.action().into());
    let act_button = Button::new(search.action().label())
        .on_press_maybe(act)
        .style(styling::primary);
    let close_button = Button::new(Action::Back.label())
        .on_press(Action::Back.into())
        .style(styling::plain);
    let top_row = Row::new()
        .push(narrowed_by)
        .push(act_button)
        .push(close_button)
        .spacing(gap::S)
        .align_y(Alignment::Center);
    let mut base = Column::new().push(top_row).spacing(gap::S);
    // above the list, which takes the room that is left
    if let Some((note, tone)) = cut_off_note(state.results.len(), search.at_most()) {
        base = base.push(Text::new(note).style(styling::tone(tone)));
    }
    if !state.results.is_empty() {
        base = base.push(Scrollable::new(results).id(Id::new(list.scroll)));
    }

    Container::new(base)
        .style(styling::modal)
        .padding(gap::M)
        .into()
}

#[derive(Debug, Default)]
pub struct SearchState {
    query: String,
    /// How far back the recently added videos go. A search for a name
    /// does not ask.
    timespan: Timespan,
    results: Vec<FuzzyResult<Video>>,
    /// The found videos something is done with: the one under the cursor,
    /// and those taken in with it.
    selection: Selection,
    last_click: Option<Instant>,
    active: bool,
}

impl SearchState {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn open(&mut self) {
        self.active = true;
    }

    pub fn close(&mut self) {
        self.active = false;
    }

    /// What the search found. The cursor stays where it was, on a row the
    /// new list has, and what was selected with it is selected no more.
    pub fn show(&mut self, results: Vec<FuzzyResult<Video>>) {
        let cursor = self.selection.cursor().unwrap_or_default();
        self.selection.move_to(cursor.checked_rem(results.len()));
        self.results = results;
    }

    /// The found videos that are selected, in the order they were found.
    pub fn selected(&self) -> Vec<Video> {
        let rows = self.selection.rows(self.results.len());
        let found = rows.and_then(|rows| self.results.get(rows));
        let videos = found.into_iter().flatten();
        videos.map(|found| found.entry.clone()).collect()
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
    /// soon after the first: that does with it what the search is for.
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
