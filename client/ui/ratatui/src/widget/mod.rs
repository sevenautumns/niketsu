use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Flex, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::scrollbar;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, ListState, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget,
    Widget,
};
use tui_textarea::{CursorMove, Input, TextArea};

use crate::theme::Theme;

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

#[derive(Default)]
pub struct TextAreaWrapper {
    inner: TextArea<'static>,
    title: Option<String>,
    borders: bool,
}

impl std::fmt::Debug for TextAreaWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.lines().join("").as_str())
    }
}

impl Clone for TextAreaWrapper {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            title: self.title.clone(),
            borders: self.borders,
        }
    }
}

impl From<(Option<String>, Option<String>, bool)> for TextAreaWrapper {
    fn from(value: (Option<String>, Option<String>, bool)) -> Self {
        // the cursor goes behind the text a field is filled with: what is
        // typed carries it on, and Backspace takes its end away
        let mut inner = TextArea::from(value.1);
        inner.move_cursor(CursorMove::End);
        TextAreaWrapper {
            inner,
            title: value.0,
            borders: value.2,
        }
    }
}

impl TextAreaWrapper {
    pub fn new(
        title: Option<String>,
        content: Option<String>,
        theme: Theme,
        borders: bool,
    ) -> Self {
        let mut text_area = Self::from((title.clone(), content, borders));
        text_area.with_style(theme);
        text_area
    }

    pub fn borderless(theme: Theme) -> Self {
        let mut text_area = Self::default();
        text_area.with_style(theme);
        text_area
    }

    fn highlight(&mut self, block_style: Style, cursor_style: Style) {
        self.inner.set_tab_length(2);
        self.inner.set_style(
            self.inner
                .style()
                .remove_modifier(ratatui::style::Modifier::DIM),
        );
        self.inner.set_cursor_style(cursor_style);
        self.with_block_style(block_style);
    }

    fn with_style(&mut self, theme: Theme) -> &mut Self {
        self.inner.set_tab_length(2);
        self.inner
            .set_style(theme.base().add_modifier(Modifier::DIM));
        self.inner.set_cursor_line_style(theme.base());
        self.inner.set_cursor_style(theme.base());
        self.with_block_style(theme.base());
        self
    }

    fn with_block_style(&mut self, style: Style) {
        let block = self.inner.block();
        let borders = match self.borders {
            true => Borders::ALL,
            false => Borders::NONE,
        };

        match block {
            Some(b) => self.inner.set_block(b.clone().style(style)),
            _ => {
                let b = match &self.title {
                    Some(t) => Block::default()
                        .title(t.clone())
                        .borders(borders)
                        .style(style),
                    _ => Block::default().borders(borders).style(style),
                };
                self.inner.set_block(b);
            }
        }
    }

    fn with_placeholder(&mut self, placeholder_text: &str) -> &mut Self {
        self.inner.set_placeholder_text(placeholder_text);
        self
    }

    fn with_mask(&mut self, placeholder_text: &str) -> &mut Self {
        self.inner.set_placeholder_text(placeholder_text);
        self.inner.set_mask_char('\u{2022}');
        self
    }

    fn get_input(&self) -> String {
        self.inner.lines().join("")
    }

    fn lines(&self) -> &[String] {
        self.inner.lines()
    }

    fn render(&self, area: Rect, buf: &mut Buffer) {
        self.inner.render(area, buf)
    }

    fn input(&mut self, input: impl Into<Input>) -> bool {
        self.inner.input(input)
    }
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

/// `name` with the characters a search matched marked. `hits` counts
/// characters, in rising order, as the matcher gives them.
///
/// A match is underlined as well as coloured: the colour is lost on the row
/// under the cursor, where the list sets its own.
fn color_hits(name: &str, hits: &[usize], style: Style) -> Line<'static> {
    let hit_style = style.fg(Color::Yellow).add_modifier(Modifier::UNDERLINED);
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
        TextAreaWrapper::new(None, Some(content.to_string()), Theme::default(), true)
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
        let line = color_hits("Señorita Ōkami - 01.mkv", &[17, 18], Style::default());
        assert_eq!(marked(&line), "01");
        assert_eq!(line.to_string(), "Señorita Ōkami - 01.mkv");
    }

    #[test]
    fn no_hits_mark_nothing() {
        let line = color_hits("Winter Garden.mkv", &[], Style::default());
        assert_eq!(marked(&line), "");
    }
}
