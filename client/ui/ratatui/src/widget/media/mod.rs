use delegate::delegate;
use niketsu_core::ui::{Action, TextField};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::Line;
use ratatui::widgets::{List, ListItem, Padding, StatefulWidget, Widget};
use tui_textarea::Input;

use super::nav::ListNavigationState;
use super::size::Span;
use super::{OverlayWidgetState, TextAreaWrapper, overlay, rule};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub struct MediaDirWidget;

#[derive(Debug, Clone)]
pub struct MediaDirWidgetState {
    media_paths: Vec<String>,
    input_field: TextAreaWrapper,
    nav_state: ListNavigationState,
    theme: ThemeWrapper,
}

impl ThemedWidget for MediaDirWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl MediaDirWidgetState {
    pub fn new(paths: Vec<String>, theme: Theme) -> Self {
        let mut widget = Self {
            media_paths: paths,
            input_field: TextAreaWrapper::default(),
            nav_state: Default::default(),
            theme: ThemeWrapper::new(theme),
        };
        widget.select(Some(0));
        widget.update_len();
        widget
    }

    fn update_len(&mut self) {
        self.nav_state.set_list_len(self.media_paths.len());
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    /// Shows `paths`, the library folders of the config. What is being
    /// typed stays.
    pub fn set_paths(&mut self, paths: Vec<String>) {
        self.media_paths = paths;
        self.update_len();
    }

    pub fn get_paths(&self) -> Vec<String> {
        self.media_paths.clone()
    }

    pub fn push_path(&mut self) {
        let path = self.input_field.get_input();
        self.media_paths.push(path);
        self.update_len();
        self.input_field = TextAreaWrapper::default();
    }

    pub fn remove_path(&mut self) {
        if let Some(i) = self.selected()
            && !self.media_paths.is_empty()
            && i < self.media_paths.len()
        {
            _ = self.media_paths.remove(i);
            // the list is shorter at once, not when core has answered
            self.update_len();
        }
    }

    pub fn reset_all(&mut self) {
        self.select(Some(0));
        self.input_field = TextAreaWrapper::default();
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
        }
    }
}

impl OverlayWidgetState for MediaDirWidgetState {
    fn size(&self, room: Size) -> Size {
        Size::new(Span::NARROW.of(room.width), Span::SHORT.of(room.height))
    }
}

impl StatefulWidget for MediaDirWidget {
    type State = MediaDirWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let outer_block = overlay(Action::OpenLibraryFolders.label(), theme);
        let [input, folders] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)])
            .areas(outer_block.inner(area));

        let media_dirs: Vec<ListItem> = state
            .media_paths
            .iter()
            .map(|folder| ListItem::new(Line::styled(folder.to_string(), theme.base())))
            .collect();

        let count = format!("{}", media_dirs.len());
        let media_path_list = List::new(media_dirs)
            .block(rule(count, theme).padding(Padding::left(1)))
            .highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        outer_block.render(area, buf);
        state
            .input_field
            .render(input, buf, theme, TextField::LibraryFolder, true);
        state.nav_state.render(media_path_list, folders, buf);
    }
}
