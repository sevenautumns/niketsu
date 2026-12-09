//! What the chat is told that an [`Action`](niketsu_core::ui::Action)
//! cannot say: what is typed, and how far the lines are scrolled.

use iced::Task;
use iced::widget::scrollable::RelativeOffset;

use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

#[derive(Debug, Clone)]
pub struct ScrollMessages(pub RelativeOffset);

impl MessageHandler for ScrollMessages {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.chat_widget_state.offset = self.0;
        Task::none()
    }
}

#[derive(Debug, Clone)]
pub struct MessageInput(pub String);

impl MessageHandler for MessageInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.chat_widget_state.message = self.0;
        Task::none()
    }
}
