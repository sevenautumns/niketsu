use std::iter;

use niketsu_core::ui::{Pane, RoomStatus, Tone, UserRow};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, ScrollbarState, StatefulWidget};

use super::nav::{Drawn, Navigate};
use super::{count_line, note_line, pane, render_scrollbar};
use crate::theme::{Theme, ThemeWrapper};

/// How far a user's status is from the widest name.
const STATUS_GAP: usize = 2;

#[derive(Debug, Clone)]
pub struct UsersWidget {
    pub theme: ThemeWrapper,
}

#[derive(Debug, Default, Clone)]
pub struct UsersWidgetState {
    rows: Vec<UserRow>,
    room: RoomStatus,
    list_state: ListState,
    vertical_scroll_state: ScrollbarState,
    drawn: Drawn,
}

impl UsersWidgetState {
    /// Shows the users of the room as core describes them, and the room.
    /// The cursor is on the first of them until it is moved, so that a
    /// pane that is entered has one, as the playlist has.
    pub fn set_users(&mut self, rows: Vec<UserRow>, room: RoomStatus) {
        self.rows = rows;
        self.room = room;
        if !self.rows.is_empty() && self.list_state.selected().is_none() {
            self.list_state.select(Some(0));
        }
    }
}

impl Navigate for UsersWidgetState {
    fn cursor(&self) -> Option<usize> {
        self.list_state.selected()
    }

    fn rows(&self) -> usize {
        self.rows.len()
    }

    fn go_to(&mut self, row: usize) {
        self.list_state.select(Some(row));
        self.vertical_scroll_state = self.vertical_scroll_state.position(row);
    }

    fn drawn(&self) -> &Drawn {
        &self.drawn
    }
}

/// The name of a user and what marks them: `alice (you, host)`.
fn name(row: &UserRow, theme: Theme) -> Line<'static> {
    let mut name = Line::from(Span::styled(row.name.to_string(), theme.base()));
    let markers: Vec<&str> = row.markers().collect();
    if !markers.is_empty() {
        let markers = format!(" ({})", markers.join(", "));
        name.push_span(Span::styled(markers, theme.tone(Tone::Muted)));
    }
    name
}

impl StatefulWidget for UsersWidget {
    type State = UsersWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = self.theme.inner();

        // ready or not is said in a column of its own, behind the names
        let names: Vec<Line> = state.rows.iter().map(|row| name(row, theme)).collect();
        let widest = names.iter().map(Line::width).max().unwrap_or(0);
        let users = names.into_iter().zip(&state.rows).map(|(mut line, row)| {
            let gap = widest - line.width() + STATUS_GAP;
            line.push_span(Span::styled(" ".repeat(gap), theme.base()));
            line.push_span(Span::styled(row.status(), theme.tone(row.tone())));
            ListItem::new(line)
        });

        let room = note_line(state.room.phrase(), state.room.tone(), theme);
        let block = pane(Pane::Users.title(), &self.theme)
            .title_top(room.right_aligned())
            .title_bottom(count_line(state.rows.len(), theme));

        let inside = block.inner(area);
        let mut users = List::new(users).block(block);
        // the cursor shows while the user is inside the pane
        if self.theme.entered() {
            users = users.highlight_style(theme.cursor());
        }
        StatefulWidget::render(users, area, buf, &mut state.list_state);
        let heights = iter::repeat_n(1, state.rows.len());
        state.drawn = Drawn::new(inside, state.list_state.offset(), heights);

        let scroll_state = state.vertical_scroll_state.content_length(state.rows.len());
        render_scrollbar(area, buf, scroll_state, state.rows.len());
    }
}
