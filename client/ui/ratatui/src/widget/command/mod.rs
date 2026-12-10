use niketsu_core::file_database::FileEntry;
use niketsu_core::ui::{FittingFolder, Listed, TextField, Tone, nothing_listed};
use niketsu_core::util::FuzzyResult;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::{Line, Span as TextSpan};
use ratatui::widgets::{
    Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, ScrollbarState, StatefulWidget,
    Widget,
};
use tui_textarea::Input;

use super::size::{self, Anchor, BORDERS, Span};
use super::{
    TextAreaWrapper, count_line, cut_off_line, mark_hits, overlay, render_nothing_listed,
    render_scrollbar,
};
use crate::command::Candidate;
use crate::keymap::{Step, command_line_prompt};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub struct CommandInputWidget;

/// The free cells between the name of what fits and what it does.
const COLUMN_GAP: usize = 2;

/// What fits what is typed, listed above the line.
#[derive(Debug, Clone, Default)]
struct Listing {
    /// What the list is of: the command line's actions, or what the action
    /// typed is done to.
    title: &'static str,
    candidates: Vec<Candidate>,
    /// Where the videos of a search of the library go once it has
    /// answered, and what comes before them; nothing while none runs.
    waiting: Option<(usize, Vec<Candidate>)>,
    /// The candidate taken last by stepping through them, as the cursor.
    list: ListState,
}

impl Listing {
    fn new(title: &'static str, candidates: Vec<Candidate>) -> Self {
        Self {
            title,
            candidates,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone)]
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

    /// Lists `candidates` above the line, under `title`.
    pub fn offer(&mut self, title: &'static str, candidates: Vec<Candidate>) {
        self.listing = Some(Listing::new(title, candidates));
    }

    /// Lists nothing above the line.
    pub fn offer_nothing(&mut self) {
        self.listing = None;
    }

    /// Lists `before` and the videos of the library, or the folders, from
    /// byte `from` on once their search has answered, under `title`. Until then the list
    /// shows what it showed if it was of the same, and nothing else.
    pub fn wait(&mut self, title: &'static str, before: Vec<Candidate>, from: usize) {
        let mut listing = match self.listing.take() {
            Some(listing) if listing.title == title => listing,
            _ => Listing::new(title, Vec::new()),
        };
        listing.list.select(None);
        listing.waiting = Some((from, before));
        self.listing = Some(listing);
    }

    /// Lists the videos of the library a search found, below what it
    /// was waiting for them with.
    pub fn answer(&mut self, found: Vec<FuzzyResult<FileEntry>>) {
        self.answer_with(|from| Candidate::of_library(from, found));
    }

    /// Lists the folders a typed path may go on to below what it was
    /// waiting for them with. Of none, and nothing else, nothing is
    /// listed: what is typed may be the folder itself.
    pub fn answer_folders(&mut self, found: Vec<FittingFolder>) {
        self.answer_with(|from| Candidate::of_folders(from, found));
        if self
            .listing
            .as_ref()
            .is_some_and(|l| l.candidates.is_empty())
        {
            self.listing = None;
        }
    }

    fn answer_with(&mut self, found: impl FnOnce(usize) -> Vec<Candidate>) {
        let Some(listing) = self.listing.as_mut() else {
            return;
        };
        let Some((from, mut candidates)) = listing.waiting.take() else {
            return;
        };
        candidates.extend(found(from));
        *listing = Listing::new(listing.title, candidates);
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
    /// Nothing while nothing is offered or a search runs that has not
    /// answered yet.
    pub fn list_area(&self, screen: Rect) -> Option<Rect> {
        let listing = self.listing.as_ref()?;
        if listing.candidates.is_empty() && listing.waiting.is_some() {
            return None;
        }
        let room = size::room(screen).as_size();
        let rows = u16::try_from(listing.candidates.len().max(1)).unwrap_or(u16::MAX);
        let height = rows
            .saturating_add(BORDERS)
            .min(Span::SHORT.of(room.height));
        let width = content_width(listing)
            .saturating_add(BORDERS)
            .min(Span::WIDE.of(room.width));
        let size = Size::new(width, height);
        Some(size::place(size, Anchor::LowerLeft, screen))
    }
}

/// How many cells the widest label of an action among `candidates` takes:
/// what the actions do is said behind it, in a column.
fn label_width(candidates: &[Candidate]) -> usize {
    let actions = candidates.iter().filter(|c| c.action.is_some());
    let widths = actions.map(|c| usize::from(size::width(&c.text)));
    widths.max().unwrap_or(0)
}

/// The cells the rows of `listing` take, its title and its count
/// included.
fn content_width(listing: &Listing) -> u16 {
    let labels = label_width(&listing.candidates);
    let said = listing
        .candidates
        .iter()
        .filter_map(|candidate| candidate.action)
        .map(|action| labels + COLUMN_GAP + usize::from(size::width(action.description())));
    let names = listing
        .candidates
        .iter()
        .map(|candidate| usize::from(size::width(&candidate.text)));
    let widest = said.chain(names).max().unwrap_or(0);
    let row = u16::try_from(CURSOR.len() + widest).unwrap_or(u16::MAX);
    let count = format!("({})", listing.candidates.len());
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

/// What fits what is typed, drawn above the command line.
pub struct CompletionWidget;

impl StatefulWidget for CompletionWidget {
    type State = CommandInputWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let Some(listing) = state.listing.as_mut() else {
            return;
        };
        let labels = label_width(&listing.candidates);
        let count = listing.candidates.len();
        let taken = listing.list.selected();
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
                if let Some(action) = candidate.action {
                    let pad = labels - usize::from(size::width(&candidate.text)) + COLUMN_GAP;
                    row.push_span(TextSpan::styled(" ".repeat(pad), style));
                    row.push_span(TextSpan::styled(
                        action.description(),
                        theme.tone(Tone::Muted),
                    ));
                }
                ListItem::new(row)
            })
            .collect();

        let block = overlay(listing.title, theme)
            .title_bottom(cut_off_line(count, theme))
            .title_bottom(count_line(count, theme));
        let inner = block.inner(area);
        let list = List::new(rows)
            .block(block)
            .highlight_symbol(CURSOR)
            .highlight_spacing(HighlightSpacing::Always)
            .highlight_style(theme.cursor());

        Clear.render(area, buf);
        StatefulWidget::render(list, area, buf, &mut listing.list);
        let scrolled = listing.list.offset();
        render_scrollbar(
            area,
            buf,
            ScrollbarState::new(count).position(taken.unwrap_or(scrolled)),
            count,
        );
        if count == 0 {
            render_nothing_listed(Listed::Found, inner, buf, theme);
        }
    }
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
        state.offer("Play", offered());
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
        state.offer("Play", offered());
        state.step(Step::Back);
        assert_eq!(state.get_input(), "play two");
    }

    #[test]
    fn with_nothing_that_fits_tab_leaves_the_line() {
        let mut state = typed("frob");
        state.step(Step::Forward);
        state.offer("Command line", vec![]);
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

    #[test]
    fn the_list_waits_for_the_library_without_losing_what_it_showed() {
        let mut state = typed("add to playlist h");
        state.offer("Add to playlist", vec![candidate("Harbour.mkv")]);
        state.wait("Add to playlist", vec![], 16);
        let screen = Rect::new(0, 0, 150, 42);
        assert!(state.waits());
        assert!(state.list_area(screen).is_some(), "what it showed stays");
        state.answer(vec![]);
        assert!(!state.waits());
        // the search found nothing, and the list says so
        assert!(state.list_area(screen).is_some());

        // of something else, it shows nothing until the search answers
        let mut state = typed("add to playlist ");
        state.offer("Command line", vec![candidate("Ready")]);
        state.wait("Add to playlist", vec![], 16);
        assert_eq!(state.list_area(screen), None);
    }

    #[test]
    fn the_list_lies_above_the_line_at_the_left() {
        let mut state = typed("");
        let screen = Rect::new(0, 0, 80, 24);
        assert_eq!(state.list_area(screen), None);
        state.offer("Command line", vec![candidate("Ready"), candidate("Play")]);
        let area = state.list_area(screen).expect("a list");
        assert_eq!((area.x, area.bottom()), (0, 23));
        assert_eq!(area.height, 2 + BORDERS);
    }
}
