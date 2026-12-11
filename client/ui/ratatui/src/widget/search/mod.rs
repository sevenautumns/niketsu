use std::marker::PhantomData;

use delegate::delegate;
use niketsu_core::fuzzy::{FuzzyEntry, FuzzySearch, FuzzySearchable};
use niketsu_core::ui::{Listed, TextField};
use niketsu_core::util::FuzzyResult;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::widgets::{List, ListItem, Padding, StatefulWidget, Widget};
use tui_textarea::Input;

use super::cut::{self, behind_cursor};
use super::nav::ListNavigationState;
use super::size::Span;
use super::{
    OverlayWidgetState, TextAreaWrapper, cut_off_line, mark_hits, overlay, render_nothing_listed,
    rule,
};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

#[derive(Debug, Clone)]
pub struct SearchWidget<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    _marker: PhantomData<(E, S)>,
}

impl<E, S> Default for SearchWidget<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    fn default() -> Self {
        Self {
            _marker: Default::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchWidgetState<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    store: Option<S>,
    /// What is searched: it names the overlay and says what to type.
    field: TextField,
    num_files: Option<usize>,
    current_result: Option<Vec<FuzzyResult<E>>>,
    input_field: TextAreaWrapper,
    nav_state: ListNavigationState,
    theme: ThemeWrapper,
}

impl<E, S> ThemedWidget for SearchWidgetState<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl<E, S> SearchWidgetState<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    pub fn new(field: TextField, theme: Theme) -> Self {
        let mut widget = Self {
            input_field: TextAreaWrapper::default(),
            theme: ThemeWrapper::new(theme),
            store: None,
            field,
            num_files: None,
            current_result: None,
            nav_state: Default::default(),
        };
        widget.select(Some(0));
        widget
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    pub fn get_selected(&self) -> Option<Vec<E>> {
        let rows = self.nav_state.selection_range()?;
        let found = self.current_result.as_ref()?.get(rows)?;
        Some(found.iter().map(|found| found.entry.clone()).collect())
    }

    /// The name of the found row under the cursor.
    pub fn name_under_cursor(&self) -> Option<String> {
        let found = self.current_result.as_ref()?.get(self.selected()?)?;
        Some(found.entry.key().to_string())
    }

    pub fn set_store(&mut self, store: S) {
        self.num_files = Some(store.len());
        self.store = Some(store);
        self.nav_state
            .set_list_len(self.num_files.unwrap_or_default());
    }

    pub fn set_result(&mut self, results: Vec<FuzzyResult<E>>) {
        if results.is_empty() {
            self.select(None);
        } else if self.selected().is_none() {
            self.select(Some(0));
        }
        self.current_result = Some(results);
        self.nav_state.set_list_len(self.len());
    }

    pub fn reset_all(&mut self) {
        self.current_result = None;
        self.select(Some(0));
        self.input_field = TextAreaWrapper::default();
        self.reset_offset();
    }

    pub fn reset_offset(&mut self) {
        self.nav_state.reset_offset();
    }

    fn len(&self) -> usize {
        match self.current_result.clone() {
            Some(vec) => vec.len(),
            None => 0,
        }
    }

    pub fn fuzzy_search(&self, query: String) -> Option<FuzzySearch<E>> {
        self.store.as_ref().map(|store| store.fuzzy_search(query))
    }

    /// Puts `text` into the field, as if it was typed.
    pub fn fill(&mut self, text: &str) {
        self.input_field = TextAreaWrapper::filled(text);
    }

    pub fn input(&mut self, event: impl Into<Input>) {
        self.input_field.input(event);
    }

    /// The list the cursor moves in.
    pub fn nav(&mut self) -> &mut ListNavigationState {
        &mut self.nav_state
    }

    delegate! {
        to self.nav_state {
            pub fn selected(&self) -> Option<usize>;
            pub fn select(&mut self, index: Option<usize>);
            pub fn increase_selection_offset(&mut self);
        }
    }
}

impl<E, S> OverlayWidgetState for SearchWidgetState<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    fn size(&self, room: Size) -> Size {
        Size::new(Span::WIDE.of(room.width), Span::TALL.of(room.height))
    }
}

impl<E, S> StatefulWidget for SearchWidget<E, S>
where
    E: FuzzyEntry,
    S: FuzzySearchable<E>,
{
    type State = SearchWidgetState<E, S>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let outer_block = overlay(state.field.label(), theme);
        let [input, found] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)])
            .areas(outer_block.inner(area));

        let nav = &state.nav_state;
        let style = |index: usize| match nav.selects(index) {
            true => theme.cursor(),
            false => theme.base(),
        };
        // without a cursor there is nothing the search found
        let filtered_files = match nav.selected() {
            Some(_) => state.current_result.as_ref().map_or(0, Vec::len),
            None => 0,
        };
        let num_files = state.num_files.unwrap_or_default();
        let rule = rule(format!("{filtered_files}/{num_files}"), theme)
            .title_top(cut_off_line(filtered_files, theme))
            .padding(Padding::left(1));
        let rows = rule.inner(found);
        let results = state.current_result.iter().flatten().take(filtered_files);
        let search_result: Vec<ListItem> = results
            .enumerate()
            .map(|(index, result)| {
                let name = mark_hits(result.entry.key(), &result.hits, style(index));
                ListItem::new(cut::fit(name, behind_cursor(rows)))
            })
            .collect();
        let search_list = List::new(search_result)
            .block(rule)
            .highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        outer_block.render(area, buf);
        state
            .input_field
            .render(input, buf, theme, state.field, true);
        state.nav_state.render(search_list, found, buf);
        // a search that has answered and found nothing says so
        if filtered_files == 0 && state.current_result.is_some() {
            render_nothing_listed(Listed::Found, rows, buf, theme);
        }
    }
}
