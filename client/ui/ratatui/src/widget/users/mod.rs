use niketsu_core::ui::{Pane, RoomStatus, Tone, UserRow};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ScrollbarState, StatefulWidget};

use super::nav::{Navigate, PAGE};
use super::{ListStateWrapper, count_line, note_line, pane, render_scrollbar};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

/// How far a user's status is from the widest name.
const STATUS_GAP: usize = 2;

#[derive(Debug, Default, Clone)]
pub struct UsersWidget;

#[derive(Debug, Default, Clone)]
pub struct UsersWidgetState {
    rows: Vec<UserRow>,
    room: RoomStatus,
    list_state: ListStateWrapper,
    vertical_scroll_state: ScrollbarState,
    theme: ThemeWrapper,
}

impl ThemedWidget for UsersWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl UsersWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme: ThemeWrapper::new(theme),
            ..Default::default()
        }
    }

    /// Shows the users of the room as core describes them, and the room.
    /// The cursor is on the first of them until it is moved, so that a
    /// pane that is entered has one, as the playlist and the recently
    /// added videos have.
    pub fn set_users(&mut self, rows: Vec<UserRow>, room: RoomStatus) {
        self.rows = rows;
        self.room = room;
        if !self.rows.is_empty() && self.list_state.selected().is_none() {
            self.list_state.select(Some(0));
        }
    }

    /// The cursor has moved: the scrollbar follows it.
    fn moved(&mut self) {
        if let Some(i) = self.list_state.selected() {
            self.vertical_scroll_state = self.vertical_scroll_state.position(i);
        }
    }
}

impl Navigate for UsersWidgetState {
    fn up(&mut self) {
        self.list_state.up();
        self.moved();
    }

    fn down(&mut self) {
        self.list_state.down(self.rows.len());
        self.moved();
    }

    fn page_up(&mut self) {
        self.list_state.jump_up(PAGE);
        self.moved();
    }

    fn page_down(&mut self) {
        self.list_state.jump_down(PAGE, self.rows.len());
        self.moved();
    }

    fn first(&mut self) {
        self.list_state.select(Some(0));
        self.moved();
    }

    fn last(&mut self) {
        self.list_state
            .select(Some(self.rows.len().saturating_sub(1)));
        self.moved();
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
        let theme = state.theme.inner();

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
        let block = pane(Pane::Users.title(), &state.theme)
            .title_top(room.right_aligned())
            .title_bottom(count_line(state.rows.len(), theme));

        let mut users = List::new(users).block(block);
        // the cursor shows while the user is inside the pane
        if state.theme.entered() {
            users = users.highlight_style(theme.cursor());
        }
        StatefulWidget::render(users, area, buf, state.list_state.inner());

        let scroll_state = state.vertical_scroll_state.content_length(state.rows.len());
        render_scrollbar(area, buf, scroll_state, state.rows.len());
    }
}
