use niketsu_core::room::UserList;
use niketsu_core::user::UserStatus;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, List, ListItem, ScrollbarState, StatefulWidget};

use super::nav::{Navigate, PAGE};
use super::{ListStateWrapper, render_scrollbar};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

#[derive(Debug, Default, Clone)]
pub struct UsersWidget;

#[derive(Debug, Default, Clone)]
pub struct UsersWidgetState {
    user_list: UserList,
    user: UserStatus,
    is_host: bool,
    list_state: ListStateWrapper,
    vertical_scroll_state: ScrollbarState,
    scroll_length: usize,
    theme: ThemeWrapper,
    active: bool,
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

    pub fn set_user_list(&mut self, user_list: UserList) {
        self.user_list = user_list;
        self.scroll_length = self.scroll_length()
    }

    fn scroll_length(&self) -> usize {
        self.user_list.len()
    }

    pub fn set_user(&mut self, user: UserStatus) {
        self.user = user;
    }

    pub fn set_is_host(&mut self, is_host: bool) {
        self.is_host = is_host;
    }

    pub fn toggle_ready(&mut self) {
        self.user.ready = !self.user.ready;
    }

    /// The cursor has moved: the scrollbar follows it, and it shows.
    fn moved(&mut self) {
        if let Some(i) = self.list_state.selected() {
            self.vertical_scroll_state = self.vertical_scroll_state.position(i);
        }
        self.set_active(true);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }
}

impl Navigate for UsersWidgetState {
    fn up(&mut self) {
        self.list_state.up();
        self.moved();
    }

    fn down(&mut self) {
        self.list_state.down(self.scroll_length);
        self.moved();
    }

    fn page_up(&mut self) {
        self.list_state.jump_up(PAGE);
        self.moved();
    }

    fn page_down(&mut self) {
        self.list_state.jump_down(PAGE, self.scroll_length);
        self.moved();
    }

    fn first(&mut self) {
        self.list_state.select(Some(0));
        self.moved();
    }

    fn last(&mut self) {
        self.list_state
            .select(Some(self.scroll_length.saturating_sub(1)));
        self.moved();
    }
}

impl StatefulWidget for UsersWidget {
    type State = UsersWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let style = state.theme.style();

        let rooms: Vec<ListItem> = state
            .user_list
            .iter()
            .map(|u| {
                let name = match u.eq(&state.user) {
                    true => arcstr::format!("{} (me)", u.name),
                    false => u.name.clone(),
                };

                match u.ready {
                    true => ListItem::new(vec![Line::styled(name.to_string(), style.green())]),
                    false => ListItem::new(vec![Line::styled(name.to_string(), style.red())]),
                }
            })
            .collect();

        let room = state.user_list.get_room_name();
        // outside a room there is no name, and nobody to host or to follow
        let title = match room.is_empty() {
            true => "Not in a room".to_string(),
            false => format!(
                "Users in room {room} [{}]",
                if state.is_host { "HOST" } else { "CLIENT" }
            ),
        };
        let messages_block = Block::default()
            .style(style)
            .title(title)
            .title_bottom(Line::from(format!("({})", state.user_list.len())).right_aligned())
            .borders(Borders::ALL);

        let mut rooms_list = List::new(rooms).block(messages_block);

        if state.active {
            rooms_list = rooms_list.highlight_style(state.theme.highlight());
        }

        StatefulWidget::render(rooms_list, area, buf, state.list_state.inner());

        let scroll_state = state
            .vertical_scroll_state
            .content_length(state.scroll_length);
        render_scrollbar(area, buf, scroll_state, state.scroll_length);
    }
}
