use niketsu_core::ui::{ChatLine, Pane, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, ScrollbarState, StatefulWidget};

use super::nav::{Drawn, Navigate};
use super::{pane, render_scrollbar};
use crate::theme::{Theme, ThemeWrapper};

/// How close to the newest line the cursor has to be to follow a new one.
const FOLLOWS: usize = 5;

pub struct ChatWidget {
    pub theme: ThemeWrapper,
}

#[derive(Debug, Default, Clone)]
pub struct ChatWidgetState {
    vertical_scroll_state: ScrollbarState,
    list_state: ListState,
    lines: Vec<ChatLine>,
    drawn: Drawn,
}

impl ChatWidgetState {
    /// Shows the chat as core describes it. A cursor on its newest lines
    /// goes on to the new one.
    pub fn set_lines(&mut self, lines: Vec<ChatLine>) {
        self.lines = lines;
        self.update_cursor_latest();
    }

    fn update_cursor_latest(&mut self) {
        let follows = match self.list_state.selected() {
            Some(index) => index >= self.lines.len().saturating_sub(FOLLOWS),
            None => !self.lines.is_empty(),
        };
        if follows {
            self.last();
        }
    }
}

impl Navigate for ChatWidgetState {
    fn cursor(&self) -> Option<usize> {
        self.list_state.selected()
    }

    fn rows(&self) -> usize {
        self.lines.len()
    }

    fn go_to(&mut self, row: usize) {
        self.list_state.select(Some(row));
        self.vertical_scroll_state = self.vertical_scroll_state.position(row);
    }

    fn drawn(&self) -> &Drawn {
        &self.drawn
    }
}

/// A chat line as rows of `width` cells: its time, who wrote it if a user
/// did, and its text in its tone. What does not fit goes on below the text,
/// not below the time.
fn rows(line: &ChatLine, width: usize, theme: Theme) -> Vec<Line<'static>> {
    let time = format!("{} ", line.time);
    let author = line.author.as_ref().map(|author| format!("{author}: "));
    let said = format!("{}{}", author.as_deref().unwrap_or_default(), line.text);
    let text = theme.tone(line.tone);
    let wrapped = textwrap::wrap(&said, width.saturating_sub(time.len()).max(1));

    let mut rows = Vec::with_capacity(wrapped.len());
    for (row, part) in wrapped.iter().enumerate() {
        let head = match row {
            0 => Span::styled(time.clone(), theme.tone(Tone::Muted)),
            _ => Span::styled(" ".repeat(time.len()), theme.base()),
        };
        // the author is on the first row, unless a name is wider than it
        let written = author.as_deref().filter(|_| row == 0);
        let spans = match written.and_then(|author| part.strip_prefix(author.trim_end())) {
            Some(rest) => {
                let name = match line.own {
                    true => theme.base().add_modifier(Modifier::BOLD),
                    false => theme.base(),
                };
                let author = part[..part.len() - rest.len()].to_string();
                vec![
                    head,
                    Span::styled(author, name),
                    Span::styled(rest.to_string(), text),
                ]
            }
            None => vec![head, Span::styled(part.to_string(), text)],
        };
        rows.push(Line::from(spans));
    }
    rows
}

impl StatefulWidget for ChatWidget {
    type State = ChatWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = self.theme.inner();
        let block = pane(Pane::Chat.title(), &self.theme);
        // the scrollbar is drawn on the border, so the lines have all of
        // what is between the borders
        let inside = block.inner(area);
        let width = inside.width as usize;

        let lines: Vec<ListItem> = state
            .lines
            .iter()
            .map(|line| ListItem::new(rows(line, width, theme)))
            .collect();

        let heights: Vec<usize> = lines.iter().map(ListItem::height).collect();
        let (lines_len, rows) = (heights.len(), heights.iter().sum());
        let mut list = List::new(lines).block(block);
        // outside the chat its newest line keeps its tone
        if self.theme.entered() {
            list = list.highlight_style(theme.cursor());
        }

        StatefulWidget::render(list, area, buf, &mut state.list_state);
        state.drawn = Drawn::new(inside, state.list_state.offset(), heights);

        let scroll_state = state.vertical_scroll_state.content_length(lines_len);
        render_scrollbar(area, buf, scroll_state, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(author: Option<&str>, text: &str) -> ChatLine {
        ChatLine {
            time: "20:15".to_string(),
            author: author.map(Into::into),
            text: text.to_string(),
            tone: Tone::Normal,
            own: false,
            over_video: false,
        }
    }

    fn text(rows: &[Line]) -> Vec<String> {
        rows.iter().map(Line::to_string).collect()
    }

    #[test]
    fn a_line_reads_time_author_text() {
        let said = rows(&line(Some("bob"), "ready"), 40, Theme::default());
        assert_eq!(text(&said), ["20:15 bob: ready"]);

        let reported = rows(&line(None, "bob paused playback"), 40, Theme::default());
        assert_eq!(text(&reported), ["20:15 bob paused playback"]);
    }

    #[test]
    fn a_long_line_goes_on_below_its_text() {
        let said = rows(
            &line(Some("bob"), "one two three four"),
            20,
            Theme::default(),
        );
        assert_eq!(text(&said), ["20:15 bob: one two", "      three four"]);
        assert!(said.iter().all(|row| row.width() <= 20));
    }

    #[test]
    fn a_line_without_text_still_has_a_row() {
        let said = rows(&line(None, ""), 20, Theme::default());
        assert_eq!(text(&said), ["20:15 "]);
    }

    #[test]
    fn a_name_wider_than_the_pane_is_wrapped_like_text() {
        let said = rows(&line(Some("a-very-long-name"), "hi"), 12, Theme::default());
        assert!(said.len() > 1);
        assert!(
            said.iter().all(|row| row.width() <= 12),
            "{:?}",
            text(&said)
        );
    }
}
