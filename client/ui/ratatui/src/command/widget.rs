use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::FuzzySearch;
use niketsu_core::ui::{
    Action, FittingFolder, FolderSearch, Listed, TextField, Tone, nothing_listed,
};
use niketsu_core::util::FuzzyResult;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect, Size};
use ratatui::text::{Line, Span as TextSpan, Text};
use ratatui::widgets::{
    Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, ScrollbarState, StatefulWidget,
    Widget,
};
use tui_textarea::Input;

use crate::command::{Candidate, signature};
use crate::keymap::{Step, command_line_prompt};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};
use crate::widget::cut::{self, behind_cursor};
use crate::widget::size::{self, Anchor, BORDERS, Span};
use crate::widget::{
    TextAreaWrapper, count_line, cut_off_line, mark_hits, overlay, render_nothing_listed,
    render_scrollbar, rule,
};

/// The line in place of the footer, and above it what fits what is
/// typed.
pub(crate) fn draw(frame: &mut Frame, state: &mut CommandInputWidgetState) {
    let area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(0), Constraint::Length(1)].as_ref())
        .split(frame.area());

    if let Some(list) = state.list_area(frame.area()) {
        frame.render_stateful_widget(CompletionWidget, list, state);
    }
    frame.render_stateful_widget(CommandInputWidget {}, area[1], state);
}

pub struct CommandInputWidget;

/// The free cells between two columns: two names of a table, or a name
/// and what it stands for.
const COLUMN_GAP: usize = 2;

/// The row of the rule between what is said of the action and what fits.
const RULE: u16 = 1;

/// The action a line names, said above what fits: as it is typed, with
/// what it is done to written as a function's parameters are, and what it
/// does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct About {
    pub action: Action,
    /// The parameter typed now, which stands out; none before the first
    /// or past the last.
    pub typing: Option<usize>,
}

/// What fits what is typed, listed above the line.
#[derive(Debug, Default)]
struct Listing {
    /// What the list is of: the command line's actions, or what the action
    /// typed is done to.
    title: &'static str,
    /// The action the line names, if it names one.
    about: Option<About>,
    candidates: Vec<Candidate>,
    /// Whether anything is offered: a list with nothing in it then says
    /// that nothing fits. Of what is the user's own, a message or a room,
    /// nothing is.
    offers: bool,
    /// The search the list waits for, and where what it finds goes once
    /// it has answered; nothing while none runs.
    waiting: Option<(usize, Search)>,
    /// The candidate taken last by stepping through them, as the cursor.
    list: ListState,
}

impl Listing {
    fn new(title: &'static str, about: Option<About>, candidates: Vec<Candidate>) -> Self {
        Self {
            title,
            about,
            candidates,
            offers: true,
            ..Default::default()
        }
    }

    /// What is said above what fits: the action stepped onto, or the one
    /// action that fits, or the one the line names.
    fn said(&self) -> Option<About> {
        let stepped = self.list.selected().and_then(|at| self.candidates.get(at));
        let named = |candidate: &Candidate| {
            candidate.action.map(|action| About {
                action,
                typing: None,
            })
        };
        if let Some(about) = stepped.and_then(named) {
            return Some(about);
        }
        match (self.about, self.candidates.as_slice()) {
            (None, [only]) => named(only),
            (about, _) => about,
        }
    }

    /// Whether what fits is a table of names, row by row: the actions,
    /// while none is named yet.
    fn is_table(&self) -> bool {
        self.about.is_none() && self.candidates.iter().all(|c| c.action.is_some())
    }

    /// The rows the list takes for what fits, `cells` wide: some even when
    /// nothing fits, to say so.
    fn candidate_rows(&self, cells: u16) -> u16 {
        let count = self.candidates.len();
        let rows = match self.is_table() {
            true => count.div_ceil(table_columns(&self.candidates, cells).len()),
            false => count,
        };
        let rows = match (rows, self.offers) {
            (0, true) => 1,
            (rows, _) => rows,
        };
        u16::try_from(rows).unwrap_or(u16::MAX)
    }
}

/// The widths of the columns of the table of `candidates` in `cells`,
/// row by row: as many columns as fit, each as wide as its widest name.
fn table_columns(candidates: &[Candidate], cells: u16) -> Vec<usize> {
    let widths: Vec<usize> = candidates
        .iter()
        .map(|c| usize::from(size::width(&c.text)))
        .collect();
    let fits = |columns: usize| {
        let mut widest = vec![0; columns];
        for (at, width) in widths.iter().enumerate() {
            widest[at % columns] = widest[at % columns].max(*width);
        }
        let total = widest.iter().sum::<usize>() + COLUMN_GAP * columns.saturating_sub(1);
        (total <= usize::from(cells)).then_some(widest)
    };
    (1..=widths.len())
        .rev()
        .find_map(fits)
        .unwrap_or_else(|| vec![widths.iter().copied().max().unwrap_or(0)])
}

/// The line that says `about`: the label, then what it is done to, the
/// parameter typed standing out.
fn signature_line(about: About, theme: Theme) -> Line<'static> {
    let (label, parameters) = signature(about.action);
    let mut line = Line::styled(label, theme.base());
    for (index, parameter) in parameters.into_iter().enumerate() {
        let style = match about.typing == Some(index) {
            true => theme.here(),
            false => theme.base(),
        };
        line.push_span(TextSpan::styled(" ", theme.base()));
        line.push_span(TextSpan::styled(parameter, style));
    }
    line
}

/// What is said of `about`, `cells` wide: its signature, and below what it
/// does.
fn said(about: About, cells: u16, theme: Theme) -> Text<'static> {
    let mut text = Text::from(signature_line(about, theme));
    let does = size::wrap(about.action.description(), cells);
    text.extend(
        does.into_iter()
            .map(|row| Line::styled(row, theme.tone(Tone::Muted))),
    );
    text
}

/// What the list waits for: a search of the library, or of the folders a
/// typed path may go on to.
#[derive(Debug)]
pub enum Search {
    Library(FuzzySearch<FileEntry>),
    Folders(FolderSearch),
}

#[derive(Debug)]
pub struct CommandInputWidgetState {
    input_field: TextAreaWrapper,
    active: bool,
    /// What fits what is typed; nothing while nothing is offered.
    listing: Option<Listing>,
    /// The lines confirmed in this run, the oldest first.
    earlier: Vec<String>,
    /// Which of them is brought back, and the line that was typed before
    /// one was.
    recalled: Option<(usize, String)>,
    theme: ThemeWrapper,
}

impl ThemedWidget for CommandInputWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl CommandInputWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            input_field: TextAreaWrapper::default(),
            theme: ThemeWrapper::new(theme),
            active: false,
            listing: None,
            earlier: Vec::new(),
            recalled: None,
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    /// Types `event` into the line. What is typed is the user's own from
    /// then on, also if it was brought back.
    pub fn input(&mut self, event: impl Into<Input>) {
        self.input_field.input(event);
        self.recalled = None;
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    fn set_line(&mut self, line: &str) {
        self.input_field = TextAreaWrapper::filled(line);
    }

    /// Lists `candidates` above the line, under `title`, and what is said
    /// of the action the line names.
    pub fn offer(&mut self, title: &'static str, about: Option<About>, candidates: Vec<Candidate>) {
        self.listing = Some(Listing::new(title, about, candidates));
    }

    /// Offers nothing, and says what it is of the action the line names,
    /// if it names one: what follows it is the user's own.
    pub fn offer_nothing(&mut self, title: &'static str, about: Option<About>) {
        self.listing = about.map(|about| Listing {
            offers: false,
            ..Listing::new(title, Some(about), Vec::new())
        });
    }

    /// Lists the videos of the library, or the folders, from byte `from`
    /// on once their `search` has answered, under `title`. Until then the
    /// list shows what it showed if it was of the same, and nothing else.
    pub fn wait(&mut self, title: &'static str, about: Option<About>, from: usize, search: Search) {
        let mut listing = match self.listing.take() {
            Some(listing) if listing.title == title => listing,
            _ => Listing::new(title, about, Vec::new()),
        };
        listing.about = about;
        listing.list.select(None);
        listing.waiting = Some((from, search));
        self.listing = Some(listing);
    }

    /// Lists what the search the list waits for found, once it has
    /// answered. Pending while none runs.
    pub async fn answered(&mut self) {
        let waiting = self.listing.as_mut().and_then(|l| l.waiting.as_mut());
        let Some((_, search)) = waiting else {
            return std::future::pending().await;
        };
        match search {
            Search::Library(search) => {
                let found = search.await;
                self.answer(found);
            }
            Search::Folders(search) => {
                let found = search.await;
                self.answer_folders(found);
            }
        }
    }

    /// Lists the videos of the library a search found, below what it
    /// was waiting for them with.
    fn answer(&mut self, found: Vec<FuzzyResult<FileEntry>>) {
        self.answer_with(|from| Candidate::of_library(from, found));
    }

    /// Lists the folders a typed path may go on to below what it was
    /// waiting for them with. Of none, and nothing else, nothing is
    /// listed: what is typed may be the folder itself.
    fn answer_folders(&mut self, found: Vec<FittingFolder>) {
        self.answer_with(|from| Candidate::of_folders(from, found));
        if let Some(listing) = self.listing.as_mut()
            && listing.candidates.is_empty()
        {
            listing.offers = false;
        }
    }

    fn answer_with(&mut self, found: impl FnOnce(usize) -> Vec<Candidate>) {
        let Some(listing) = self.listing.as_mut() else {
            return;
        };
        let Some((from, _)) = listing.waiting.take() else {
            return;
        };
        *listing = Listing::new(listing.title, listing.about, found(from));
    }

    /// Whether a search of the library is waited for.
    pub fn waits(&self) -> bool {
        self.listing.as_ref().is_some_and(|l| l.waiting.is_some())
    }

    /// Takes the next of what fits in place of what is typed, or the one
    /// before; from the last on to the first, and the other way round.
    pub fn step(&mut self, step: Step) {
        let line = self.get_input();
        let Some(listing) = self.listing.as_mut() else {
            return;
        };
        let count = listing.candidates.len();
        if count == 0 {
            return;
        }
        let to = match (listing.list.selected(), step) {
            (None, Step::Forward) => 0,
            (None, Step::Back) => count - 1,
            (Some(at), Step::Forward) => (at + 1) % count,
            (Some(at), Step::Back) => (at + count - 1) % count,
        };
        listing.list.select(Some(to));
        let line = listing.candidates[to].taken(&line);
        self.set_line(&line);
    }

    /// Brings back the line typed before the one shown, or the one after;
    /// after the last, the line that was typed before one was brought back.
    pub fn recall(&mut self, step: Step) {
        let last = match self.earlier.len() {
            0 => return,
            count => count - 1,
        };
        let (at, typed) = match (self.recalled.take(), step) {
            (None, Step::Back) => (last, self.get_input()),
            (None, Step::Forward) => return,
            (Some((at, typed)), Step::Back) => (at.saturating_sub(1), typed),
            (Some((at, typed)), Step::Forward) if at < last => (at + 1, typed),
            (Some((_, typed)), Step::Forward) => {
                self.set_line(&typed);
                return;
            }
        };
        let line = self.earlier[at].clone();
        self.set_line(&line);
        self.recalled = Some((at, typed));
    }

    /// The line as it is confirmed. It is kept to be brought back, and the
    /// command line is empty and closed.
    pub fn confirm(&mut self) -> String {
        let line = self.get_input();
        let new = self.earlier.last() != Some(&line);
        if !line.trim().is_empty() && new {
            self.earlier.push(line.clone());
        }
        self.reset();
        line
    }

    /// Empties and closes the command line. The lines typed before stay.
    pub fn reset(&mut self) {
        self.input_field = TextAreaWrapper::default();
        self.active = false;
        self.listing = None;
        self.recalled = None;
    }

    /// Where what fits is listed on `screen`: above the line, at the left.
    /// Nothing while nothing is offered or said, or a search runs that has
    /// not answered yet.
    pub fn list_area(&self, screen: Rect) -> Option<Rect> {
        let listing = self.listing.as_ref()?;
        if listing.candidates.is_empty() && listing.waiting.is_some() && listing.said().is_none() {
            return None;
        }
        let room = size::room(screen).as_size();
        let width = content_width(listing)
            .saturating_add(BORDERS)
            .min(Span::WIDE.of(room.width));
        let cells = width.saturating_sub(BORDERS);
        let said = listing
            .said()
            .map(|about| about_rows(about, cells))
            .unwrap_or(0);
        let rows = listing.candidate_rows(cells);
        let rule = match said > 0 && rows > 0 {
            true => RULE,
            false => 0,
        };
        let height = (said + rule + rows)
            .saturating_add(BORDERS)
            .min(Span::SHORT.of(room.height));
        let size = Size::new(width, height);
        Some(size::place(size, Anchor::LowerLeft, screen))
    }
}

/// The rows what is said of `about` takes, `cells` wide.
fn about_rows(about: About, cells: u16) -> u16 {
    let does = size::wrap(about.action.description(), cells).len();
    u16::try_from(1 + does).unwrap_or(u16::MAX)
}

/// The cells the rows of `listing` take, its title and its count
/// included: what fits all in one row of a table, or in a list a name and
/// what it stands for, and what is said of its action.
fn content_width(listing: &Listing) -> u16 {
    let candidates = &listing.candidates;
    let names = candidates.iter().map(|c| usize::from(size::width(&c.text)));
    let widest = names.clone().max().unwrap_or(0);
    let rows = match listing.is_table() {
        true => {
            let all = names.clone().sum::<usize>();
            all + COLUMN_GAP * candidates.len().saturating_sub(1)
        }
        false => {
            let notes = candidates
                .iter()
                .filter_map(|c| c.note.as_deref())
                .map(|note| widest + COLUMN_GAP + usize::from(size::width(note)));
            CURSOR.len() + notes.chain(names).max().unwrap_or(0)
        }
    };
    let said = listing.said().map(|about| {
        let line = signature_line(about, Theme::default()).width();
        let does = usize::from(size::width(about.action.description()));
        line.max(does)
    });
    let widest = rows.max(said.unwrap_or(0));
    let row = u16::try_from(widest).unwrap_or(u16::MAX);
    let count = format!("({})", candidates.len());
    let frame = size::width(listing.title) + size::width(&count) + 1;
    let (nothing, _) = nothing_listed(Listed::Found);
    row.max(frame).max(size::width(nothing))
}

impl StatefulWidget for CommandInputWidget {
    type State = CommandInputWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let prompt = match state.active {
            true => command_line_prompt(),
            false => String::new(),
        };
        let width = Line::raw(prompt.as_str()).width() as u16;
        let [prompt_area, input] =
            Layout::horizontal([Constraint::Length(width), Constraint::Min(0)]).areas(area);

        Paragraph::new(prompt)
            .style(theme.base())
            .render(prompt_area, buf);
        state
            .input_field
            .render(input, buf, theme, TextField::CommandLine, state.active);
    }
}

/// What fits what is typed, drawn above the command line: while no action
/// is named, a table of the actions that fit, by their labels; once one
/// is, what it is done to and what it does, and below what fits the
/// parameter typed.
pub struct CompletionWidget;

impl StatefulWidget for CompletionWidget {
    type State = CommandInputWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let Some(listing) = state.listing.as_mut() else {
            return;
        };
        let count = listing.candidates.len();
        let mut block = overlay(listing.title, theme);
        if listing.offers {
            block = block
                .title_bottom(cut_off_line(count, theme))
                .title_bottom(count_line(count, theme));
        }
        let inner = block.inner(area);
        Clear.render(area, buf);
        block.render(area, buf);

        let said_rows = listing
            .said()
            .map(|about| about_rows(about, inner.width))
            .unwrap_or(0);
        let rule_rows = match said_rows > 0 && listing.candidate_rows(inner.width) > 0 {
            true => RULE,
            false => 0,
        };
        let [said_area, rule_area, fits_area] = Layout::vertical([
            Constraint::Length(said_rows),
            Constraint::Length(rule_rows),
            Constraint::Min(0),
        ])
        .areas(inner);
        if let Some(about) = listing.said() {
            said(about, inner.width, theme).render(said_area, buf);
        }
        rule(String::new(), theme).render(rule_area, buf);

        if count == 0 {
            if listing.offers {
                render_nothing_listed(Listed::Found, fits_area, buf, theme);
            }
            return;
        }
        match listing.is_table() {
            true => render_table(listing, fits_area, area, buf, theme),
            false => render_list(listing, fits_area, area, buf, theme),
        }
    }
}

/// The candidates as a table, row by row, the best first: the one stepped
/// onto is the cursor, and its row is shown. `frame` is the overlay the
/// table lies in, which its scrollbar is drawn on.
fn render_table(listing: &Listing, area: Rect, frame: Rect, buf: &mut Buffer, theme: Theme) {
    let candidates = &listing.candidates;
    let widths = table_columns(candidates, area.width);
    let columns = widths.len();
    let taken = listing.list.selected();
    let shown = usize::from(area.height.max(1));
    let row_of_taken = taken.map_or(0, |at| at / columns);
    let first = row_of_taken.saturating_sub(shown - 1);
    let lines = candidates
        .chunks(columns)
        .skip(first)
        .take(shown)
        .enumerate()
        .map(|(row, names)| {
            let mut line = Line::default();
            for (column, candidate) in names.iter().enumerate() {
                let at = (first + row) * columns + column;
                let style = match taken == Some(at) {
                    true => theme.cursor(),
                    false => theme.base(),
                };
                let name = mark_hits(&candidate.text, &candidate.hits, style);
                let pad = widths[column].saturating_sub(name.width()) + COLUMN_GAP;
                line.spans.extend(name.spans);
                line.push_span(TextSpan::styled(" ".repeat(pad), theme.base()));
            }
            line
        });
    Text::from_iter(lines).render(area, buf);
    let rows = candidates.len().div_ceil(columns);
    render_scrollbar(
        frame,
        buf,
        ScrollbarState::new(rows).position(row_of_taken),
        rows,
    );
}

/// The candidates as a list, one a row, each with what it stands for.
fn render_list(listing: &mut Listing, area: Rect, frame: Rect, buf: &mut Buffer, theme: Theme) {
    let count = listing.candidates.len();
    let taken = listing.list.selected();
    let names = listing
        .candidates
        .iter()
        .map(|candidate| usize::from(size::width(&candidate.text)));
    let widest = names.max().unwrap_or(0);
    let rows: Vec<ListItem> = listing
        .candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let style = match taken == Some(index) {
                true => theme.cursor(),
                false => theme.base(),
            };
            let mut row = mark_hits(&candidate.text, &candidate.hits, style);
            if let Some(note) = &candidate.note {
                let pad = widest - usize::from(size::width(&candidate.text)) + COLUMN_GAP;
                row.push_span(TextSpan::styled(" ".repeat(pad), style));
                row.push_span(TextSpan::styled(note.clone(), theme.tone(Tone::Muted)));
            }
            ListItem::new(cut::fit(row, behind_cursor(area)))
        })
        .collect();
    let list = List::new(rows)
        .highlight_symbol(CURSOR)
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_style(theme.cursor());
    StatefulWidget::render(list, area, buf, &mut listing.list);
    let scrolled = listing.list.offset();
    render_scrollbar(
        frame,
        buf,
        ScrollbarState::new(count).position(taken.unwrap_or(scrolled)),
        count,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(text: &str) -> Candidate {
        Candidate {
            from: 5,
            text: text.to_string(),
            hits: vec![],
            action: None,
            note: None,
            quoted: false,
        }
    }

    fn typed(line: &str) -> CommandInputWidgetState {
        let mut state = CommandInputWidgetState::new(Theme::default());
        state.set_line(line);
        state
    }

    #[test]
    fn tab_takes_what_fits_in_turn_and_round() {
        let offered = || vec![candidate("one"), candidate("two")];
        let mut state = typed("play h");
        state.offer("Play", None, offered());
        state.step(Step::Forward);
        assert_eq!(state.get_input(), "play one");
        state.step(Step::Forward);
        assert_eq!(state.get_input(), "play two");
        state.step(Step::Forward);
        assert_eq!(state.get_input(), "play one");
        state.step(Step::Back);
        assert_eq!(state.get_input(), "play two");

        // and from the last when it starts back
        let mut state = typed("play h");
        state.offer("Play", None, offered());
        state.step(Step::Back);
        assert_eq!(state.get_input(), "play two");
    }

    #[test]
    fn with_nothing_that_fits_tab_leaves_the_line() {
        let mut state = typed("frob");
        state.step(Step::Forward);
        state.offer("Command line", None, vec![]);
        state.step(Step::Forward);
        assert_eq!(state.get_input(), "frob");
    }

    #[test]
    fn earlier_lines_come_back_and_the_typed_one_after_them() {
        let mut state = typed("ready");
        assert_eq!(state.confirm(), "ready");
        state.set_line("rescan library");
        state.confirm();
        // the same line twice in a row is kept once, an empty one not
        state.set_line("rescan library");
        state.confirm();
        state.set_line("  ");
        state.confirm();
        assert_eq!(state.earlier, ["ready", "rescan library"]);

        state.set_line("sto");
        state.recall(Step::Back);
        assert_eq!(state.get_input(), "rescan library");
        state.recall(Step::Back);
        assert_eq!(state.get_input(), "ready");
        state.recall(Step::Back);
        assert_eq!(state.get_input(), "ready");
        state.recall(Step::Forward);
        assert_eq!(state.get_input(), "rescan library");
        state.recall(Step::Forward);
        assert_eq!(state.get_input(), "sto");
        state.recall(Step::Forward);
        assert_eq!(state.get_input(), "sto");
    }

    #[test]
    fn closing_the_line_keeps_the_earlier_ones() {
        let mut state = typed("ready");
        state.confirm();
        state.set_line("half");
        state.reset();
        assert_eq!(state.get_input(), "");
        state.recall(Step::Back);
        assert_eq!(state.get_input(), "ready");
    }

    #[tokio::test]
    async fn the_list_waits_for_the_library_without_losing_what_it_showed() {
        let search = || Search::Folders(FolderSearch::new(String::new()));
        let mut state = typed("add to playlist h");
        state.offer("Add to playlist", None, vec![candidate("Harbour.mkv")]);
        state.wait("Add to playlist", None, 16, search());
        let screen = Rect::new(0, 0, 150, 42);
        assert!(state.waits());
        assert!(state.list_area(screen).is_some(), "what it showed stays");
        state.answer(vec![]);
        assert!(!state.waits());
        // the search found nothing, and the list says so
        assert!(state.list_area(screen).is_some());

        // of something else, it shows nothing until the search answers
        let mut state = typed("add to playlist ");
        state.offer("Command line", None, vec![candidate("Ready")]);
        state.wait("Add to playlist", None, 16, search());
        assert_eq!(state.list_area(screen), None);
    }

    #[test]
    fn the_list_lies_above_the_line_at_the_left() {
        let mut state = typed("");
        let screen = Rect::new(0, 0, 80, 24);
        assert_eq!(state.list_area(screen), None);
        state.offer(
            "Command line",
            None,
            vec![candidate("Ready"), candidate("Play")],
        );
        let area = state.list_area(screen).expect("a list");
        assert_eq!((area.x, area.bottom()), (0, 23));
        assert_eq!(area.height, 2 + BORDERS);
    }
}
