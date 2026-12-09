use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Padding, Row, StatefulWidget, Table, TableState, Widget};

use super::nav::{Navigate, PAGE};
use super::size::{BORDERS, Span};
use super::{OverlayWidgetState, overlay, rule, size};
use crate::keymap::{self, Binding, Context};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub struct HelpWidget;

/// What stands between two keys of a binding.
const KEYS: &str = ", ";

/// The row of the rule between what the help says of an action and the
/// bindings.
const RULE: u16 = 1;

/// The free cells in front of a binding.
const INDENT: u16 = 1;

/// The free cells between the keys of a binding and its action.
const COLUMN_GAP: u16 = 2;

/// The help: a tab for every context of the keymap, and in it a row for
/// every binding. Nothing here is written by hand: the keys come from the
/// keymap, the words from the actions.
#[derive(Debug, Clone)]
pub struct HelpWidgetState {
    tab: Context,
    table: TableState,
    theme: ThemeWrapper,
}

impl ThemedWidget for HelpWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl HelpWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            tab: Context::Panes,
            table: TableState::new().with_selected(0),
            theme: ThemeWrapper::new(theme),
        }
    }

    /// Turns to the tab that lists `context`, with the cursor on its first
    /// binding.
    pub fn show(&mut self, context: Context) {
        self.tab = context.within().unwrap_or(context);
        self.table = TableState::new().with_selected(0);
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

    fn bindings(&self) -> Vec<&'static Binding> {
        keymap::listed(self.tab).collect()
    }

    /// The row the cursor is on.
    fn selected(&self) -> usize {
        self.table.selected().unwrap_or(0)
    }

    /// Puts the cursor on `row`, or on the last one if there are fewer.
    fn select(&mut self, row: usize) {
        let last = self.bindings().len().saturating_sub(1);
        self.table.select(Some(row.min(last)));
    }
}

impl Navigate for HelpWidgetState {
    fn up(&mut self) {
        self.select(self.selected().saturating_sub(1));
    }

    fn down(&mut self) {
        self.select(self.selected().saturating_add(1));
    }

    fn page_up(&mut self) {
        self.select(self.selected().saturating_sub(PAGE));
    }

    fn page_down(&mut self) {
        self.select(self.selected().saturating_add(PAGE));
    }

    fn first(&mut self) {
        self.select(0);
    }

    fn last(&mut self) {
        self.select(usize::MAX);
    }
}

impl OverlayWidgetState for HelpWidgetState {
    /// The same on every tab, so that turning the tabs moves nothing: wide
    /// enough for the widest row of any, and no taller than the longest.
    fn size(&self, room: Size) -> Size {
        let width = Span::NARROW.at_least(widest_row() + BORDERS).of(room.width);
        let said = said_rows(width.saturating_sub(BORDERS));
        let longest = tabs().map(|tab| tab.len()).max().unwrap_or(0);
        let all = usize::from(said + RULE + BORDERS) + longest;
        let height = Span::SHORT.of(room.height);
        Size::new(width, height.min(u16::try_from(all).unwrap_or(height)))
    }
}

/// The bindings of every tab.
fn tabs() -> impl Iterator<Item = Vec<&'static Binding>> {
    Context::tabs().map(|tab| keymap::listed(tab).collect())
}

/// The cells a tab takes for the keys of its bindings: those of the widest.
fn keys_width(bindings: &[&Binding]) -> u16 {
    let keys = bindings.iter().map(|binding| binding.key_names(KEYS));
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
        let theme = state.theme.inner();
        let help_block = overlay(Action::OpenHelp.label(), theme);
        let inner = help_block.inner(area);
        let [said_area, listed] = Layout::vertical([
            Constraint::Length(said_rows(inner.width)),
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
        let rows = bindings
            .iter()
            .map(|binding| Row::new([binding.key_names(KEYS), binding.action.label().to_string()]));

        let tabs = Context::tabs().count();
        let tab = Context::tabs()
            .position(|tab| tab == state.tab)
            .unwrap_or(0)
            + 1;
        let widths = [Constraint::Length(keys_width), Constraint::Min(0)];
        let table = Table::new(rows, widths)
            .column_spacing(COLUMN_GAP)
            .block(
                rule(format!("{tab}/{tabs}"), theme)
                    .title(Line::styled(state.tab.title(), theme.base()))
                    .padding(Padding::left(INDENT)),
            )
            .style(theme.base())
            .row_highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        help_block.render(area, buf);
        description.render(said_area, buf);
        StatefulWidget::render(table, listed, buf, &mut state.table);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_turn_in_a_circle() {
        let mut help = HelpWidgetState::new(Theme::default());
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
        let mut help = HelpWidgetState::new(Theme::default());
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
        let mut help = HelpWidgetState::new(Theme::default());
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
