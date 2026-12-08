use std::sync::Arc;

use niketsu_core::ui::PlayerMessage;
use niketsu_core::user::UserStatus;
use niketsu_core::util::RingBuffer;
use ratatui::buffer::Buffer;
use ratatui::layout::{Margin, Rect};
use ratatui::style::Stylize;
use ratatui::symbols::scrollbar;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, List, ListItem, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget,
};

use super::ListStateWrapper;
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct ChatWidget;

#[derive(Debug, Default, Clone)]
pub struct ChatWidgetState {
    vertical_scroll_state: ScrollbarState,
    list_state: ListStateWrapper,
    user: UserStatus,
    messages: Arc<RingBuffer<PlayerMessage>>,
    theme: ThemeWrapper,
}

impl ThemedWidget for ChatWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl ChatWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme: ThemeWrapper::new(theme),
            ..Default::default()
        }
    }

    pub fn set_messages(&mut self, messages: Arc<RingBuffer<PlayerMessage>>) {
        self.messages = messages;
    }

    pub fn set_user(&mut self, user: UserStatus) {
        self.user = user;
    }

    fn set_vertical_scroll_state(&mut self) {
        if let Some(i) = self.list_state.selected() {
            self.vertical_scroll_state = self.vertical_scroll_state.position(i);
        }
    }

    pub fn next(&mut self) {
        self.list_state.next();
        self.set_vertical_scroll_state();
    }

    pub fn previous(&mut self) {
        self.list_state.limited_previous(self.messages.len());
        self.set_vertical_scroll_state();
    }

    pub fn jump_next(&mut self, offset: usize) {
        self.list_state.jump_next(offset);
        self.set_vertical_scroll_state();
    }

    pub fn jump_previous(&mut self, offset: usize) {
        self.list_state
            .limited_jump_previous(offset, self.messages.len());
        self.set_vertical_scroll_state();
    }

    pub fn jump_start(&mut self) {
        self.list_state.select(Some(0));
        self.set_vertical_scroll_state();
    }

    pub fn jump_end(&mut self) {
        self.list_state
            .select(Some(self.messages.len().saturating_sub(1)));
        self.set_vertical_scroll_state();
    }

    pub fn update_cursor_latest(&mut self) {
        if let Some(index) = self.list_state.selected() {
            if index >= self.messages.len().saturating_sub(5) {
                self.list_state
                    .select(Some(self.messages.len().saturating_sub(1)));
                self.vertical_scroll_state = self
                    .vertical_scroll_state
                    .position(self.messages.len().saturating_sub(1));
            }
        } else if !self.messages.is_empty() {
            self.jump_end();
        }
    }
}

impl StatefulWidget for ChatWidget {
    type State = ChatWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        use niketsu_core::ui::MessageSource::*;
        let style = state.theme.style();

        let messages_block = Block::default()
            .style(style)
            .title("Chat")
            .borders(Borders::ALL);
        // the scrollbar is drawn on the border, so the lines have all of
        // what is between the borders
        let width = messages_block.inner(area).width as usize;

        let messages: Vec<ListItem> = state
            .messages
            .iter()
            .map(|t| {
                let head_message = format!(" at {}:", t.timestamp.format("%H:%M:%S"));
                let head_line = match &t.source {
                    UserMessage(user_name) => {
                        let name = match state.user.name.eq(user_name) {
                            true => Span::styled(user_name, state.theme.base().green()),
                            false => Span::raw(user_name),
                        };
                        Line::from(vec![name, Span::raw(head_message)])
                    }
                    UserAction(user_name) => {
                        let message = format!("User action of {user_name}{head_message}");
                        Line::styled(message, state.theme.accent())
                    }
                    Room => {
                        let message = format!("Room notification{head_message}");
                        Line::styled(message, state.theme.base().light_red())
                    }
                    Internal => {
                        let message = format!("Internal notification{head_message}");
                        Line::styled(message, state.theme.base().red())
                    }
                };
                let tail_message = textwrap::fill(t.message.as_str(), width);
                let mut message_lines: Vec<Line> = tail_message
                    .split('\n')
                    .map(|l| Line::from(l.to_string()).style(style))
                    .collect();
                message_lines.insert(0, head_line);
                ListItem::new(message_lines)
            })
            .collect();

        let messages_len = messages.len();
        let messages_list = List::new(messages)
            .gray()
            .block(messages_block)
            .highlight_style(state.theme.highlight());

        StatefulWidget::render(messages_list, area, buf, state.list_state.inner());

        let scrollbar = Scrollbar::default()
            .orientation(ScrollbarOrientation::VerticalRight)
            .symbols(scrollbar::VERTICAL)
            .begin_symbol(None)
            .end_symbol(None);

        let mut state = state.vertical_scroll_state;
        state = state.content_length(messages_len);
        scrollbar.render(
            area.inner(Margin {
                vertical: 1,
                horizontal: 0,
            }),
            buf,
            &mut state,
        );
    }
}
