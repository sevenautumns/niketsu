//! A search of the window: a field its query is typed into, and below it
//! the videos it found, with the cursor on one of them. The library and the
//! playlist are searched in the same modal; a [`Search`] says where the
//! videos come from and what is done with a found one. The recently added
//! videos are a search of the library as well, by when a video came and
//! not by its name: in place of the field they have their time span. And
//! the saved playlists are searched in it: there a row is a playlist, which
//! stands for all of its videos, shown beside the list.

use std::time::Instant;

use iced::widget::text::{Span, Wrapping};
use iced::widget::{
    Button, Column, Container, Id, Row, Scrollable, Text, TextInput, pick_list, rich_text, span,
};
use iced::{Alignment, Element, Length};
use itertools::Itertools;
use niketsu_core::playlist::Video;
use niketsu_core::ui::{
    Action, Listed, SEARCHES, Selection, TextField, Timespan, Tone, cut_off_note, nothing_listed,
    video_count,
};

use self::message::{Click, Query, TimespanChange};
use crate::message::Message;
use crate::shortcuts;
use crate::styling::{self, space as gap};
use crate::widget::operation::List;
use crate::widget::playlist::MAX_DOUBLE_CLICK_INTERVAL;
use crate::widget::{Heading, hinted};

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
    /// The playlists saved from the user's rooms, for one whose videos
    /// are added to the playlist.
    Saved,
}

impl Search {
    /// The action that opens the search.
    pub const fn opens(self) -> Action {
        match self {
            Search::Library => Action::SearchLibrary,
            Search::Playlist => Action::SearchPlaylist,
            Search::Recent => Action::ShowRecentlyAdded,
            Search::Saved => Action::OpenSavedPlaylists,
        }
    }

    /// What is done with what was found, by the primary button of the
    /// search, by Enter and by a second click on a found video.
    pub const fn action(self) -> Action {
        match self {
            Search::Library | Search::Recent | Search::Saved => Action::AddToPlaylist,
            Search::Playlist => Action::GoToVideo,
        }
    }

    /// Whether several found rows can be selected. Several videos are
    /// added together; the playlist goes to one, and of the saved
    /// playlists one is added.
    pub const fn selects_several(self) -> bool {
        match self {
            Search::Library | Search::Recent => true,
            Search::Playlist | Search::Saved => false,
        }
    }

    /// Whether a found row stands for more videos than it names, which
    /// are then shown beside the list for the row under the cursor.
    const fn shows_videos(self) -> bool {
        match self {
            Search::Saved => true,
            Search::Library | Search::Playlist | Search::Recent => false,
        }
    }

    /// The field the search is typed into, where it looks for a name. The
    /// recently added videos have none: a time span is picked for them.
    const fn field(self) -> Option<TextField> {
        match self {
            Search::Library => Some(TextField::LibrarySearch),
            Search::Playlist => Some(TextField::PlaylistSearch),
            Search::Saved => Some(TextField::SavedPlaylistSearch),
            Search::Recent => None,
        }
    }

    /// The id of the field the search is typed into, where it has one.
    pub const fn query(self) -> Option<&'static str> {
        match self {
            Search::Library => Some("library_search_query"),
            Search::Playlist => Some("playlist_search_query"),
            Search::Saved => Some("saved_playlists_query"),
            Search::Recent => None,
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
            Search::Saved => List {
                scroll: "saved_playlists",
                reached: "saved_playlists_reached",
            },
        }
    }
}

/// An entry of the list of searches: the action that opens one, and the
/// keys that do so as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Opens(Action);

impl std::fmt::Display for Opens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.label())?;
        match shortcuts::keys_of(self.0) {
            Some(keys) => write!(f, " ({keys})"),
            None => Ok(()),
        }
    }
}

/// What the list of searches offers, in its order.
pub fn searches_offered(plays: bool) -> impl Iterator<Item = Action> {
    [
        Some(Action::SearchLibrary),
        Some(Action::SearchPlaylist),
        plays.then_some(Action::GoToPlaying),
        Some(Action::ShowRecentlyAdded),
        Some(Action::OpenSavedPlaylists),
    ]
    .into_iter()
    .flatten()
}

/// The searches in one list, opened from the control [`SEARCHES`] names:
/// of the library and of the playlist, the recently added videos and the
/// saved playlists, and the way to the playing video, while one plays.
pub fn searches(plays: bool) -> Element<'static, Message> {
    let entries: Vec<Opens> = searches_offered(plays).map(Opens).collect();
    pick_list(entries, None::<Opens>, |Opens(action)| action.into())
        .placeholder(SEARCHES)
        .style(styling::action_list)
        .into()
}

/// A row of what a search found: what it says, where the search matched
/// that, and the videos it stands for. A found video stands for itself, a
/// saved playlist for the videos it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// The characters of the name the search matched, by their place.
    pub hits: Vec<usize>,
    pub videos: Vec<Video>,
}

impl Found {
    /// A video the search found by `hits` in its name.
    pub fn video(video: Video, hits: Vec<usize>) -> Self {
        Self {
            name: video.as_str().to_string(),
            hits,
            videos: vec![video],
        }
    }
}

/// The name of a found row, with what the search matched underlined.
fn name(found: &Found) -> Vec<Span<'_, String>> {
    found
        .name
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
    let results = Scrollable::new(results).id(Id::new(list.scroll));
    // beside the found rows, what the one under the cursor stands for
    let results: Element<'_, Message> = match search.shows_videos() {
        true => Row::new()
            .push(Container::new(results).width(Length::Fill))
            .push(videos(state.under_cursor()))
            .spacing(gap::M)
            .into(),
        false => results.into(),
    };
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
            let heading = Heading::new(search.opens().title()).count(state.results.len());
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
        .push(hinted(close_button, Action::Back))
        .spacing(gap::S)
        .align_y(Alignment::Center);
    let mut base = Column::new().push(top_row).spacing(gap::S);
    // above the list, which takes the room that is left
    if let Some((note, tone)) = cut_off_note(state.results.len()) {
        base = base.push(Text::new(note).style(styling::tone(tone)));
    }
    if !state.results.is_empty() {
        base = base.push(results);
    } else if state.answered {
        // a search that has answered and found nothing says so
        let list = match search {
            Search::Recent => Listed::RecentlyAdded,
            Search::Library | Search::Playlist | Search::Saved => Listed::Found,
        };
        let (note, tone) = nothing_listed(list);
        base = base.push(Text::new(note).style(styling::tone(tone)));
    }

    Container::new(base)
        .style(styling::modal)
        .padding(gap::M)
        .into()
}

/// The videos a found row stands for: how many they are, and their names
/// in their order.
fn videos(found: Option<&Found>) -> Element<'_, Message> {
    let videos = found
        .map(|found| found.videos.as_slice())
        .unwrap_or_default();
    let count = Text::new(video_count(videos.len())).style(styling::tone(Tone::Muted));
    let names = videos
        .iter()
        .map(|video| Text::new(video.as_str()).wrapping(Wrapping::None).into());
    let names = Column::with_children(names)
        .spacing(gap::XS)
        .width(Length::Fill)
        .clip(true);
    Column::new()
        .push(count)
        .push(Scrollable::new(names))
        .spacing(gap::S)
        .padding(gap::XS)
        .width(Length::Fill)
        .into()
}

#[derive(Debug, Default)]
pub struct SearchState {
    query: String,
    /// How far back the recently added videos go. A search for a name
    /// does not ask.
    timespan: Timespan,
    results: Vec<Found>,
    /// Whether a search has answered, so that no results are its answer
    /// and not one still coming.
    answered: bool,
    /// How often the search was asked to look, so that an answer is known
    /// as the one to the last asking.
    asked: u64,
    /// The found rows something is done with: the one under the cursor,
    /// and those taken in with it.
    selection: Selection,
    last_click: Option<Instant>,
    active: bool,
}

impl SearchState {
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Opens the search anew, as the TUI's: nothing typed, nothing found
    /// yet, the cursor on the first row it will find. The time span of the
    /// recently added videos stays as it was picked. Until the search it
    /// asks for now answers, an empty list is not its answer.
    pub fn open(&mut self) {
        self.active = true;
        self.answered = false;
        self.query.clear();
        self.results.clear();
        self.selection = Selection::default();
    }

    pub fn close(&mut self) {
        self.active = false;
    }

    /// The search is asked to look once more. What it is told comes back
    /// with the answer, which is taken only if no asking came after.
    pub fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// What the search found. The cursor stays where it was, on a row the
    /// new list has, and what was selected with it is selected no more.
    pub fn show(&mut self, results: Vec<Found>) {
        let cursor = self.selection.cursor().unwrap_or_default();
        self.selection.move_to(cursor.checked_rem(results.len()));
        self.results = results;
        self.answered = true;
    }

    /// The videos of the found rows that are selected, in the order they
    /// were found.
    pub fn selected(&self) -> Vec<Video> {
        let rows = self.selection.rows(self.results.len());
        let found = rows.and_then(|rows| self.results.get(rows));
        let found = found.into_iter().flatten();
        found.flat_map(|found| found.videos.clone()).collect()
    }

    /// The found row under the cursor.
    fn under_cursor(&self) -> Option<&Found> {
        self.results.get(self.selection.cursor()?)
    }

    /// Whether a found row is under the cursor: there is something to do
    /// what the search is for with.
    pub fn has_selected(&self) -> bool {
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
