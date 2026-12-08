use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{
    Block, Borders, Padding, Paragraph, Row, StatefulWidget, Table, TableState, Widget,
};

use super::OverlayWidgetState;
use super::nav::{Navigate, PAGE};
use crate::keymap::{self, Binding, Context};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct HelpWidget;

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
    fn area(&self, r: Rect) -> Rect {
        self.default_area(r)
    }
}

impl StatefulWidget for HelpWidget {
    type State = HelpWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let style = state.theme.style();
        let help_block = Block::default()
            .title(Action::OpenHelp.label())
            .borders(Borders::ALL)
            .style(style);

        let layout = Layout::default()
            .constraints([Constraint::Length(1), Constraint::Min(3)].as_ref())
            .horizontal_margin(1)
            .vertical_margin(1)
            .split(area);

        let bindings = state.bindings();
        // what the action under the cursor does
        let description = bindings
            .get(state.selected())
            .map(|binding| binding.action.description())
            .unwrap_or_default();
        let description = Paragraph::new(description).style(style);

        let keys: Vec<String> = bindings
            .iter()
            .map(|binding| binding.key_names(", "))
            .collect();
        let keys_width = keys.iter().map(String::len).max().unwrap_or(0) as u16;
        let rows = keys
            .into_iter()
            .zip(&bindings)
            .map(|(keys, binding)| Row::new([keys, binding.action.label().to_string()]));

        let tabs = Context::tabs().count();
        let tab = Context::tabs()
            .position(|tab| tab == state.tab)
            .unwrap_or(0)
            + 1;
        let widths = [Constraint::Length(keys_width), Constraint::Min(0)];
        let table = Table::new(rows, widths)
            .column_spacing(2)
            .block(
                Block::default()
                    .title(state.tab.title())
                    .title_top(Line::from(format!("{tab}/{tabs}")).right_aligned())
                    .borders(Borders::TOP)
                    .padding(Padding::new(1, 0, 0, 1)),
            )
            .style(style)
            .row_highlight_style(state.theme.highlight())
            .highlight_symbol("> ");

        help_block.render(area, buf);
        description.render(layout[0], buf);
        StatefulWidget::render(table, layout[1], buf, &mut state.table);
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
