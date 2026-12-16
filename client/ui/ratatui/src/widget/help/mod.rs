use std::iter;

use crossterm::event::KeyEvent;
use niketsu_core::ui::{Action, Listed, MARK_TEXT, TextField, Tone, help_fits, nothing_listed};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Padding, Row, StatefulWidget, Table, TableState, Widget};

use super::nav::{Drawn, Navigate};
use super::size::{BORDERS, Span};
use super::{OverlayWidgetState, TextAreaWrapper, note_line, overlay, rule, size};
use crate::command;
use crate::keymap::{self, Binding, Context};
use crate::theme::{CURSOR, Theme};

pub struct HelpWidget {
    pub theme: Theme,
}

/// What stands between two keys of a binding.
const KEYS: &str = ", ";

/// The row of the rule between what the help says of an action and the
/// bindings.
const RULE: u16 = 1;

/// The free cells in front of a binding.
const INDENT: u16 = 1;

/// The free cells between the keys of a binding and its action.
const COLUMN_GAP: u16 = 2;

/// The row of the filter.
const FILTER: u16 = 1;

/// The help: a tab for every context of the keymap, and in it a row for
/// every binding. Nothing here is written by hand: the keys come from the
/// keymap, the words from the actions.
///
/// With something typed into its filter it lists the bindings of every
/// tab that fit it, as core decides it (`help_fits`), each with the title
/// of its tab.
#[derive(Debug, Clone)]
pub struct HelpWidgetState {
    tab: Context,
    table: TableState,
    filter: TextAreaWrapper,
    /// Whether what is typed goes into the filter.
    filtering: bool,
    /// Where the filter, the line that names the tab and the bindings were
    /// drawn last.
    filter_area: Rect,
    tab_area: Rect,
    drawn: Drawn,
}

impl HelpWidgetState {
    pub fn new() -> Self {
        Self {
            tab: Context::Panes,
            table: TableState::new().with_selected(0),
            filter: TextAreaWrapper::default(),
            filtering: false,
            filter_area: Rect::default(),
            tab_area: Rect::default(),
            drawn: Drawn::default(),
        }
    }

    /// Turns to the tab that lists `context`, with the cursor on its first
    /// binding and nothing in the filter.
    pub fn show(&mut self, context: Context) {
        self.tab = context.listed_on();
        self.table = TableState::new().with_selected(0);
        self.filter = TextAreaWrapper::default();
        self.filtering = false;
    }

    /// Whether what is typed goes into the filter.
    pub fn filtering(&self) -> bool {
        self.filtering
    }

    /// Where the filter is.
    pub fn filter_area(&self) -> Rect {
        self.filter_area
    }

    /// Where the line is that names the tab.
    pub fn tab_area(&self) -> Rect {
        self.tab_area
    }

    /// What is typed goes into the filter, behind what it holds.
    pub fn start_filter(&mut self) {
        self.filtering = true;
    }

    /// What is typed goes to the tabs again. The filter is kept, or with
    /// `drop` emptied.
    pub fn stop_filter(&mut self, drop: bool) {
        self.filtering = false;
        if drop {
            self.filter = TextAreaWrapper::default();
            self.table.select(Some(0));
        }
    }

    /// A key typed into the filter. The cursor goes to the first binding
    /// that fits.
    pub fn input(&mut self, event: KeyEvent) {
        if self.filter.input(event) {
            self.table = TableState::new().with_selected(0);
        }
    }

    fn filtered(&self) -> Option<String> {
        let typed = self.filter.get_input();
        (!typed.trim().is_empty()).then_some(typed)
    }

    pub fn next_tab(&mut self) {
        self.turn(1);
    }

    pub fn previous_tab(&mut self) {
        self.turn(-1);
    }

    /// Turns `by` tabs on, from the last one to the first and the other
    /// way round.
    fn turn(&mut self, by: isize) {
        let tabs: Vec<Context> = Context::tabs().collect();
        let at = tabs.iter().position(|tab| *tab == self.tab).unwrap_or(0);
        let to = (at as isize + by).rem_euclid(tabs.len() as isize);
        self.show(tabs[to as usize]);
    }

    /// The bindings listed: those of the tab, or of every tab that fit
    /// the filter.
    fn bindings(&self) -> Vec<&'static Binding> {
        let Some(typed) = self.filtered() else {
            return keymap::listed(self.tab).collect();
        };
        let fits = |binding: &&Binding| help_fits(&typed, binding.action, &binding.key_names(KEYS));
        Context::tabs()
            .flat_map(keymap::listed)
            .filter(fits)
            .collect()
    }

    /// The row the cursor is on.
    fn selected(&self) -> usize {
        self.table.selected().unwrap_or(0)
    }
}

impl Navigate for HelpWidgetState {
    fn cursor(&self) -> Option<usize> {
        self.table.selected()
    }

    fn rows(&self) -> usize {
        self.bindings().len()
    }

    fn go_to(&mut self, row: usize) {
        self.table.select(Some(row));
    }

    fn drawn(&self) -> &Drawn {
        &self.drawn
    }
}

impl OverlayWidgetState for HelpWidgetState {
    /// The same on every tab, so that turning the tabs moves nothing: wide
    /// enough for the widest row of any, and no taller than the longest.
    fn size(&self, room: Size) -> Size {
        let width = Span::NARROW.at_least(widest_row() + BORDERS).of(room.width);
        let said = said_rows(width.saturating_sub(BORDERS));
        let longest = tabs().map(|tab| tab.len()).max().unwrap_or(0);
        let all = usize::from(said + FILTER + RULE + BORDERS) + longest;
        let height = Span::SHORT.of(room.height);
        Size::new(width, height.min(u16::try_from(all).unwrap_or(height)))
    }
}

/// What triggers `binding`, as the help writes it: its keys, or for an
/// action typed on the command line, how it is typed, its name and what
/// it takes.
fn keys(binding: &Binding) -> String {
    let typed = binding.context == Context::CommandLine && binding.keys.is_empty();
    match command::signature(binding.action) {
        (name, parameters) if typed => iter::once(name.to_string())
            .chain(parameters)
            .collect::<Vec<_>>()
            .join(" "),
        _ => binding.key_names(KEYS),
    }
}

/// The bindings of every tab.
fn tabs() -> impl Iterator<Item = Vec<&'static Binding>> {
    Context::tabs().map(|tab| keymap::listed(tab).collect())
}

/// The cells a tab takes for the keys of its bindings: those of the widest.
fn keys_width(bindings: &[&Binding]) -> u16 {
    let keys = bindings.iter().map(|binding| keys(binding));
    keys.map(|keys| size::width(&keys)).max().unwrap_or(0)
}

/// The cells the widest row of any tab takes: the cursor, the keys and the
/// action of a binding.
fn widest_row() -> u16 {
    let row = |tab: Vec<&Binding>| {
        let actions = tab
            .iter()
            .map(|binding| size::width(binding.action.label()));
        INDENT + size::width(CURSOR) + keys_width(&tab) + COLUMN_GAP + actions.max().unwrap_or(0)
    };
    tabs().map(row).max().unwrap_or(0)
}

/// What the help says of `action`, in rows of `cells` cells.
fn said(action: Action, cells: u16) -> Vec<String> {
    size::wrap(action.description(), cells)
}

/// The rows the help keeps for what it says of an action, `cells` cells
/// wide: as many as the longest of them takes.
fn said_rows(cells: u16) -> u16 {
    let rows = tabs()
        .flatten()
        .map(|binding| said(binding.action, cells).len());
    u16::try_from(rows.max().unwrap_or(0)).unwrap_or(u16::MAX)
}

impl StatefulWidget for HelpWidget {
    type State = HelpWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = self.theme;
        let terminals = format!("{}: {MARK_TEXT}", keymap::MARK_TEXT);
        let help_block = overlay(Action::OpenHelp.label(), theme).title_bottom(note_line(
            terminals,
            Tone::Muted,
            theme,
        ));
        let inner = help_block.inner(area);
        let [said_area, filter_area, listed] = Layout::vertical([
            Constraint::Length(said_rows(inner.width)),
            Constraint::Length(FILTER),
            Constraint::Min(0),
        ])
        .areas(inner);

        let bindings = state.bindings();
        // what the action under the cursor does
        let description = bindings
            .get(state.selected())
            .map(|binding| said(binding.action, inner.width))
            .unwrap_or_default();
        let description = Text::from_iter(description).style(theme.base());

        let keys_width = keys_width(&bindings);
        let filtered = state.filtered().is_some();
        // found by the filter, a binding says the tab it is listed on
        let rows = bindings.iter().map(|binding| {
            let mut cells = vec![Line::raw(keys(binding)), Line::raw(binding.action.label())];
            if filtered {
                let tab = binding.context.listed_on().title();
                cells.push(Line::styled(tab, theme.tone(Tone::Muted)));
            }
            Row::new(cells)
        });

        let (title, note) = match filtered {
            true => (Action::FilterHelp.label(), bindings.len().to_string()),
            false => {
                let tabs = Context::tabs().count();
                let tab = Context::tabs()
                    .position(|tab| tab == state.tab)
                    .unwrap_or(0)
                    + 1;
                (state.tab.title(), format!("{tab}/{tabs}"))
            }
        };
        // the tab of a found binding is a column only while it is filtered
        let widths = match filtered {
            true => vec![
                Constraint::Length(keys_width),
                Constraint::Min(0),
                Constraint::Min(0),
            ],
            false => vec![Constraint::Length(keys_width), Constraint::Min(0)],
        };
        let block = rule(note, theme)
            .title(Line::styled(title, theme.base()))
            .padding(Padding::left(INDENT));
        let table = Table::new(rows, widths)
            .column_spacing(COLUMN_GAP)
            .block(block.clone())
            .style(theme.base())
            .row_highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        help_block.render(area, buf);
        description.render(said_area, buf);
        let filtering = state.filtering;
        match filtering || state.filtered().is_some() {
            true => state
                .filter
                .render(filter_area, buf, theme, TextField::HelpFilter, filtering),
            // the key that types into it, before what to type
            false => {
                let key = keymap::bindings(Context::Help)
                    .find(|binding| binding.action == Action::FilterHelp)
                    .map(|binding| binding.key_names(KEYS))
                    .unwrap_or_default();
                let placeholder = TextField::HelpFilter.placeholder();
                Line::styled(format!(" {key} {placeholder}"), theme.tone(Tone::Muted))
                    .render(filter_area, buf);
            }
        }
        state.filter_area = filter_area;
        state.tab_area = listed.rows().next().unwrap_or_default();
        let inside = block.inner(listed);
        if bindings.is_empty() {
            let (note, tone) = nothing_listed(Listed::Found);
            block.render(listed, buf);
            Line::styled(note, theme.tone(tone)).render(inside, buf);
        } else {
            StatefulWidget::render(table, listed, buf, &mut state.table);
        }
        let heights = iter::repeat_n(1, bindings.len());
        state.drawn = Drawn::new(inside, state.table.offset(), heights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_turn_in_a_circle() {
        let mut help = HelpWidgetState::new();
        let first = help.tab;
        help.previous_tab();
        assert_eq!(Some(help.tab), Context::tabs().last());
        help.next_tab();
        assert_eq!(help.tab, first);

        let tabs = Context::tabs().count();
        for _ in 0..tabs {
            help.next_tab();
        }
        assert_eq!(help.tab, first);
    }

    #[test]
    fn a_part_of_a_context_is_shown_on_its_tab() {
        let mut help = HelpWidgetState::new();
        help.show(Context::SettingsTheme);
        assert_eq!(help.tab, Context::Settings);
        let listed = |action| help.bindings().iter().any(|b| b.action == action);
        // what the settings bind, what their fields bind, and the fields
        // that are typed
        assert!(listed(Action::RestoreDefaults));
        assert!(listed(Action::ChooseTheme));
        assert!(listed(Action::SetRelay));
    }

    #[test]
    fn the_cursor_stays_on_the_bindings() {
        let mut help = HelpWidgetState::new();
        help.up();
        assert_eq!(help.selected(), 0);
        help.last();
        assert_eq!(help.selected(), help.bindings().len() - 1);
        help.page_down();
        assert_eq!(help.selected(), help.bindings().len() - 1);
        help.first();
        help.down();
        assert_eq!(help.selected(), 1);
    }
}
