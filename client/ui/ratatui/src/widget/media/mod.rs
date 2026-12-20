use std::iter;
use std::path::is_separator;

use delegate::delegate;
use niketsu_core::ui::{
    Action, FittingFolder, TextField, above, browse_from, folder_to_add, inside,
};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::Line;
use ratatui::widgets::{
    HighlightSpacing, List, ListItem, ListState, Padding, StatefulWidget, Widget,
};
use tui_textarea::Input;

use super::cut::{self, behind_cursor};
use super::nav::{Drawn, ListNavigationState, Navigate};
use super::size::{self, Span};
use super::{OverlayWidgetState, TextAreaWrapper, cut_off_line, mark_hits, overlay, rule};
use crate::keymap::Step;
use crate::theme::{CURSOR, Theme};

pub struct MediaDirWidget {
    pub theme: Theme,
}

#[derive(Debug, Clone)]
pub struct MediaDirWidgetState {
    media_paths: Vec<String>,
    input_field: TextAreaWrapper,
    nav_state: ListNavigationState,
    /// The folders what is typed may go on to.
    fitting: Vec<FittingFolder>,
    /// The one of them taken last by stepping through them, as the cursor.
    stepped: ListState,
    /// Whether they have the keyboard: a folder is browsed for.
    browsing: bool,
    /// The folder gone up out of while browsing, as [`inside`] writes it:
    /// the cursor goes onto it once the folder above is listed.
    left: Option<String>,
    /// Where the field and the folders that fit were drawn last.
    field_area: Rect,
    drawn: Drawn,
}

impl MediaDirWidgetState {
    pub fn new(paths: Vec<String>) -> Self {
        let mut widget = Self {
            media_paths: paths,
            input_field: TextAreaWrapper::default(),
            nav_state: Default::default(),
            fitting: Vec::new(),
            stepped: ListState::default(),
            browsing: false,
            left: None,
            field_area: Rect::default(),
            drawn: Drawn::default(),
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

    /// Adds the folder to add for what is typed, as core decides it
    /// ([`folder_to_add`]), and says whether there was one; while browsing,
    /// the folder under the cursor, or with none the one listed. The field
    /// is left empty either way.
    pub fn push_path(&mut self) -> bool {
        let typed = match self.under_cursor().filter(|_| self.browsing) {
            Some(found) => found.path.clone(),
            None => self.input_field.get_input(),
        };
        let folder = folder_to_add(&typed, &self.media_paths);
        self.input_field = TextAreaWrapper::default();
        self.set_fitting(Vec::new());
        self.stop_browsing();
        let Some(folder) = folder else {
            return false;
        };
        self.media_paths.push(folder);
        self.update_len();
        true
    }

    /// Lists `found`, the folders what is typed may go on to, under the
    /// field. While browsing, the cursor is on the folder just left, or
    /// else on the first, as a file manager puts it.
    pub fn set_fitting(&mut self, found: Vec<FittingFolder>) {
        self.fitting = found;
        self.stepped = ListState::default();
        if !self.browsing || self.fitting.is_empty() {
            return;
        }
        let left = self.left.take();
        let left = left.and_then(|left| {
            let mut listed = self.fitting.iter();
            listed.position(|found| inside(&found.path) == left)
        });
        self.stepped.select(Some(left.unwrap_or(0)));
    }

    /// The folder stepped onto.
    pub fn under_cursor(&self) -> Option<&FittingFolder> {
        self.stepped.selected().and_then(|at| self.fitting.get(at))
    }

    /// The folders listed under the field.
    pub fn fitting(&self) -> &[FittingFolder] {
        &self.fitting
    }

    /// Takes the next of the folders that fit in place of what is typed,
    /// or the one before; from the last on to the first, and the other way
    /// round. They stay listed until something is typed. While browsing,
    /// the field keeps the folder listed.
    pub fn step(&mut self, step: Step) {
        let count = self.fitting.len();
        if count == 0 {
            return;
        }
        let to = match (self.stepped.selected(), step) {
            (None, Step::Forward) => 0,
            (None, Step::Back) => count - 1,
            (Some(at), Step::Forward) => (at + 1) % count,
            (Some(at), Step::Back) => (at + count - 1) % count,
        };
        self.go_to(to);
    }

    /// Where the field is.
    pub fn field_area(&self) -> Rect {
        self.field_area
    }

    /// Starts to browse for a folder: the field holds the folder whose
    /// folders are listed, what is typed or the home folder, as the
    /// location of a file manager, and the list has the keyboard.
    pub fn browse(&mut self) {
        let from = browse_from(&self.input_field.get_input());
        self.input_field = TextAreaWrapper::filled(&from);
        self.browsing = true;
        self.left = None;
    }

    /// Whether a folder is browsed for.
    pub fn browsing(&self) -> bool {
        self.browsing
    }

    /// Goes back to typing. The field keeps what it holds, the folder
    /// listed, and no folder is under the cursor: Tab starts from the
    /// first.
    pub fn stop_browsing(&mut self) {
        self.stepped = ListState::default();
        self.browsing = false;
        self.left = None;
    }

    /// Goes into the folder stepped onto: the field lists its folders.
    /// Says whether there was one.
    pub fn go_in(&mut self) -> bool {
        let Some(found) = self.under_cursor() else {
            return false;
        };
        self.input_field = TextAreaWrapper::filled(&inside(&found.path));
        self.left = None;
        true
    }

    /// Goes up to the folder above the one listed, which is the field up
    /// to its last separator, and remembers the one left. Says whether
    /// there is one.
    pub fn go_up(&mut self) -> bool {
        let typed = self.input_field.get_input();
        let listed = typed.rfind(is_separator).map_or("", |at| &typed[..=at]);
        let Some(up) = above(listed) else {
            return false;
        };
        self.left = Some(listed.to_string());
        self.input_field = TextAreaWrapper::filled(&up);
        true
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
        self.set_fitting(Vec::new());
        self.stop_browsing();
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

/// The folders that fit. Up and Down go round them.
impl Navigate for MediaDirWidgetState {
    fn cursor(&self) -> Option<usize> {
        self.stepped.selected()
    }

    fn rows(&self) -> usize {
        self.fitting.len()
    }

    /// The field takes the folder, but while browsing.
    fn go_to(&mut self, row: usize) {
        let Some(found) = self.fitting.get(row) else {
            return;
        };
        self.stepped.select(Some(row));
        if !self.browsing {
            self.input_field = TextAreaWrapper::filled(&found.path);
        }
    }

    fn drawn(&self) -> &Drawn {
        &self.drawn
    }

    fn up(&mut self) {
        self.step(Step::Back);
    }

    fn down(&mut self) {
        self.step(Step::Forward);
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
        let theme = self.theme;
        let outer_block = overlay(Action::OpenLibraryFolders.title(), theme);
        let [input, below] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)])
            .areas(outer_block.inner(area));
        // the folders that fit, under a rule of their own, and the library
        // folders below them
        let fitting_rows = match state.fitting.len() {
            0 => 0,
            count => u16::try_from(count + 1)
                .unwrap_or(u16::MAX)
                .min(size::fitting(below.height)),
        };
        let [fitting, folders] =
            Layout::vertical([Constraint::Length(fitting_rows), Constraint::Min(0)]).areas(below);

        let count = format!("{}", state.media_paths.len());
        let block = rule(count, theme).padding(Padding::left(1));
        let rows = block.inner(folders);
        let width = behind_cursor(rows);
        let media_dirs: Vec<ListItem> = state
            .media_paths
            .iter()
            .map(|folder| {
                ListItem::new(cut::fit(Line::styled(folder.as_str(), theme.base()), width))
            })
            .collect();

        // while a folder is browsed for, the cursor that moves is the other
        let cursor = match state.browsing {
            true => theme.resting_cursor(),
            false => theme.cursor(),
        };
        let media_path_list = List::new(media_dirs)
            .highlight_style(cursor)
            .highlight_symbol(CURSOR);

        outer_block.render(area, buf);
        state
            .input_field
            .render(input, buf, theme, TextField::LibraryFolder, true);
        block.render(folders, buf);
        state.nav_state.render(media_path_list, rows, buf);
        state.field_area = input;
        state.drawn = Drawn::default();
        if !state.fitting.is_empty() {
            render_fitting(state, fitting, buf, theme);
        }
    }
}

/// The folders a typed path may go on to, in `area` under the field: a
/// rule that counts them, then the folders, what fits the typed underlined.
fn render_fitting(state: &mut MediaDirWidgetState, area: Rect, buf: &mut Buffer, theme: Theme) {
    let count = state.fitting.len();
    let taken = state.stepped.selected();
    let block = rule(format!("{count}"), theme)
        .title_top(cut_off_line(count, theme))
        .padding(Padding::left(1));
    let inside = block.inner(area);
    let width = behind_cursor(inside);
    let rows: Vec<ListItem> = state
        .fitting
        .iter()
        .enumerate()
        .map(|(index, found)| {
            let style = match taken == Some(index) {
                true => theme.cursor(),
                false => theme.base(),
            };
            ListItem::new(cut::fit(mark_hits(&found.path, &found.hits, style), width))
        })
        .collect();
    let list = List::new(rows)
        .block(block)
        .highlight_symbol(CURSOR)
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_style(theme.cursor());
    StatefulWidget::render(list, area, buf, &mut state.stepped);
    state.drawn = Drawn::new(inside, state.stepped.offset(), iter::repeat_n(1, count));
}
