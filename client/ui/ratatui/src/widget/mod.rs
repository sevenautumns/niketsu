use niketsu_core::ui::{TextField, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Flex, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::scrollbar;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, ListState, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget,
    Widget,
};
use tui_textarea::{CursorMove, Input, TextArea};

use crate::theme::{CURSOR, Theme, ThemeWrapper};

pub(crate) mod chat;
pub(crate) mod chat_input;
pub(crate) mod command;
pub(crate) mod database;
pub(crate) mod footer;
pub(crate) mod help;
pub(crate) mod login;
pub(crate) mod media;
pub(crate) mod nav;
pub(crate) mod options;
pub(crate) mod playlist;
pub(crate) mod playlist_browser;
pub(crate) mod recently;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod users;

/// What stands in front of a row the cursor is not on: as wide as the
/// cursor's mark.
const NO_CURSOR: &str = "  ";

/// The rows, or the columns, the border of a frame takes.
const BORDERS: u16 = 2;

/// How far the value of a form's row is from the widest label.
const FORM_GAP: usize = 2;

pub trait OverlayWidgetState {
    fn area(&self, r: Rect) -> Rect;
    fn default_area(&self, r: Rect) -> Rect {
        let height = self.default_height(r);
        let width = self.default_width(r);

        let [area] = Layout::vertical([Constraint::Length(height)])
            .flex(Flex::SpaceAround)
            .areas(r);

        let [popup_layout] = Layout::horizontal([Constraint::Length(width)])
            .flex(Flex::SpaceAround)
            .areas(area);
        popup_layout
    }
    fn extended_area(&self, r: Rect) -> Rect {
        let [area] = Layout::vertical([Constraint::Percentage(80)])
            .flex(Flex::Center)
            .areas(r);

        let [popup_layout] = Layout::horizontal([Constraint::Percentage(80)])
            .flex(Flex::Center)
            .areas(area);
        popup_layout
    }
    /// The area of a form of `rows` rows: as tall as they and its border
    /// are, in the middle of the screen.
    fn form_area(&self, r: Rect, rows: u16) -> Rect {
        let [area] = Layout::vertical([Constraint::Length(rows + BORDERS)])
            .flex(Flex::Center)
            .areas(r);
        let [area] = Layout::horizontal([Constraint::Length(self.default_width(r))])
            .flex(Flex::Center)
            .areas(area);
        area
    }
    fn default_width(&self, r: Rect) -> u16 {
        r.width / 2
    }
    fn default_height(&self, r: Rect) -> u16 {
        match r.height {
            0..=40 => r.height,
            _ => r.height / 2,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct ListStateWrapper {
    inner: ListState,
}

impl ListStateWrapper {
    fn up(&mut self) {
        let i = match self.inner.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.inner.select(Some(i));
    }

    fn wrapping_up(&mut self, len: usize) {
        let index = match self.inner.selected() {
            Some(i) => {
                if i == 0 {
                    len.saturating_sub(1)
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.inner.select(Some(index));
    }

    fn jump_up(&mut self, offset: usize) {
        if let Some(i) = self.selected() {
            self.inner.select(Some(i.saturating_sub(offset)));
        }
    }

    fn wrapping_down(&mut self, len: usize) {
        let index = match self.inner.selected() {
            Some(i) => {
                if i >= len.saturating_sub(1) {
                    0
                } else {
                    i.saturating_add(1)
                }
            }
            None => 0,
        };
        self.inner.select(Some(index));
    }

    fn down(&mut self, len: usize) {
        let index = match self.inner.selected() {
            Some(i) => {
                if i >= len.saturating_sub(1) {
                    len.saturating_sub(1)
                } else {
                    i.saturating_add(1)
                }
            }
            None => 0,
        };
        self.inner.select(Some(index));
    }

    fn jump_down(&mut self, offset: usize, len: usize) {
        if let Some(i) = self.selected() {
            let jump_index = usize::min(i.saturating_add(offset), len.saturating_sub(1));
            self.inner.select(Some(jump_index));
        }
    }

    fn select(&mut self, index: Option<usize>) {
        self.inner.select(index);
    }

    fn selected(&self) -> Option<usize> {
        self.inner.selected()
    }

    fn inner(&mut self) -> &mut ListState {
        &mut self.inner
    }
}

/// A field the user types into: one row of text, without a frame.
#[derive(Default, Clone)]
pub struct TextAreaWrapper {
    inner: TextArea<'static>,
}

impl std::fmt::Debug for TextAreaWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.lines().join("").as_str())
    }
}

impl TextAreaWrapper {
    /// A field that holds `content`. The cursor is behind it: what is typed
    /// carries it on, and Backspace takes its end away.
    pub fn filled(content: &str) -> Self {
        let mut inner = TextArea::from([content]);
        inner.move_cursor(CursorMove::End);
        Self { inner }
    }

    /// Shows a dot for every character of the field.
    fn masked(mut self) -> Self {
        self.inner.set_mask_char('\u{2022}');
        self
    }

    fn get_input(&self) -> String {
        self.inner.lines().join("")
    }

    fn lines(&self) -> &[String] {
        self.inner.lines()
    }

    fn input(&mut self, input: impl Into<Input>) -> bool {
        self.inner.input(input)
    }

    /// Draws the field. While it is empty it says what `field` takes; its
    /// cursor shows while the user is `typing` into it.
    fn render(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: Theme,
        field: TextField,
        typing: bool,
    ) {
        let cursor = match typing {
            true => theme.text_cursor(),
            false => theme.base(),
        };
        self.inner.set_tab_length(2);
        self.inner.set_style(theme.base());
        self.inner.set_cursor_line_style(theme.base());
        self.inner.set_cursor_style(cursor);
        self.inner.set_placeholder_text(field.placeholder());
        self.inner.set_placeholder_style(theme.tone(Tone::Muted));
        self.inner.render(area, buf)
    }
}

/// The frame of a pane. Its border has the accent while the focus is on the
/// pane, and its title is bold as well while the user is inside.
fn pane(title: &'static str, theme: &ThemeWrapper) -> Block<'static> {
    Block::bordered()
        .style(theme.base())
        .border_style(theme.border())
        .title(Line::styled(title, theme.title()))
}

/// The frame of an overlay. The user is inside it for as long as it shows.
fn overlay(title: &'static str, theme: Theme) -> Block<'static> {
    Block::bordered()
        .style(theme.base())
        .border_style(theme.tone(Tone::Accent))
        .title(Line::styled(title, theme.here()))
}

/// A rule across an overlay, between two of its sections. `note` is said
/// at its right end.
fn rule(note: String, theme: Theme) -> Block<'static> {
    Block::default()
        .style(theme.base())
        .borders(Borders::TOP)
        .title_top(note_line(note, Tone::Muted, theme).right_aligned())
}

/// What a frame says besides its title, in `tone`.
fn note_line(note: impl Into<String>, tone: Tone, theme: Theme) -> Line<'static> {
    Line::styled(note.into(), theme.tone(tone))
}

/// How many of something a list holds, for the lower right of its frame.
fn count_line(count: usize, theme: Theme) -> Line<'static> {
    note_line(format!("({count})"), Tone::Muted, theme).right_aligned()
}

/// A row of a form: the cursor's mark if the cursor is on it, and its
/// label, `width` cells wide in all.
fn form_label(label: &str, on_it: bool, width: usize, theme: Theme) -> Line<'static> {
    let (mark, style) = match on_it {
        true => (CURSOR, theme.here()),
        false => (NO_CURSOR, theme.base()),
    };
    Line::styled(format!("{mark}{label:<width$}"), style)
}

/// How wide the labels of a form are drawn: the cursor's mark, the widest
/// of them, and the gap to the value.
fn form_label_width(labels: &[&str]) -> u16 {
    let widest = labels.iter().map(|label| Line::raw(*label).width()).max();
    (CURSOR.len() + widest.unwrap_or(0) + FORM_GAP) as u16
}

/// Draws a scrollbar on the right border of the bordered `area`, unless all
/// `rows` of its content fit between its borders.
fn render_scrollbar(area: Rect, buf: &mut Buffer, mut state: ScrollbarState, rows: usize) {
    let track = area.inner(Margin::new(0, 1));
    if rows <= track.height as usize {
        return;
    }
    Scrollbar::default()
        .orientation(ScrollbarOrientation::VerticalRight)
        .symbols(scrollbar::VERTICAL)
        .begin_symbol(None)
        .end_symbol(None)
        .render(track, buf, &mut state);
}

/// `name` with the characters a search matched underlined. `hits` counts
/// characters, in rising order, as the matcher gives them.
///
/// The underline is all that marks a match, and it stays on the row under
/// the cursor, where the list sets the colours.
fn mark_hits(name: &str, hits: &[usize], style: Style) -> Line<'static> {
    let hit_style = style.add_modifier(Modifier::UNDERLINED);
    let mut hits = hits.iter().copied().peekable();
    let spans = name
        .chars()
        .enumerate()
        .map(|(index, char)| match hits.next_if_eq(&index) {
            Some(_) => Span::styled(char.to_string(), hit_style),
            None => Span::styled(char.to_string(), style),
        });
    Line::from_iter(spans)
}

#[cfg(test)]
mod tests {
    use tui_textarea::Key;

    use super::*;

    fn marked(line: &Line) -> String {
        line.spans
            .iter()
            .filter(|span| span.style.add_modifier.contains(Modifier::UNDERLINED))
            .map(|span| span.content.as_ref())
            .collect()
    }

    fn filled(content: &str) -> TextAreaWrapper {
        TextAreaWrapper::filled(content)
    }

    #[test]
    fn a_filled_field_is_typed_into_behind_its_text() {
        let mut field = filled("autumnal.de");
        field.input(Input {
            key: Key::Char('x'),
            ..Default::default()
        });
        assert_eq!(field.get_input(), "autumnal.dex");

        field.input(Input {
            key: Key::Backspace,
            ..Default::default()
        });
        field.input(Input {
            key: Key::Backspace,
            ..Default::default()
        });
        assert_eq!(field.get_input(), "autumnal.d");
    }

    #[test]
    fn an_empty_field_is_typed_into_from_its_start() {
        let mut field = filled("");
        field.input(Input {
            key: Key::Char('x'),
            ..Default::default()
        });
        assert_eq!(field.get_input(), "x");
    }

    #[test]
    fn hits_are_counted_in_characters() {
        // ñ and Ō take two bytes each
        let line = mark_hits("Señorita Ōkami - 01.mkv", &[17, 18], Style::default());
        assert_eq!(marked(&line), "01");
        assert_eq!(line.to_string(), "Señorita Ōkami - 01.mkv");
    }

    #[test]
    fn no_hits_mark_nothing() {
        let line = mark_hits("Winter Garden.mkv", &[], Style::default());
        assert_eq!(marked(&line), "");
    }
}
