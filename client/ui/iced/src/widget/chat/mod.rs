use iced::widget::scrollable::RelativeOffset;
use iced::widget::text::Span;
use iced::widget::{Button, Column, Id, Row, Scrollable, Text, TextInput, rich_text, span};
use iced::{Element, Length, Task};
use niketsu_core::ui::{Action, ChatLine, Pane, TextField, Tone};

use self::message::{MessageInput, ScrollMessages};
use super::{Heading, hinted, pane};
use crate::message::Message;
use crate::styling::{self, space as gap};

pub mod message;

/// The id of what the lines of the chat scroll in.
const LINES: &str = "messages";
/// The id of the field a message is typed into.
pub const MESSAGE: &str = "message";

pub fn view(state: &ChatWidgetState) -> Element<'_, Message> {
    let lines = Column::with_children(state.lines.iter().map(line))
        .spacing(gap::XS)
        .width(Length::Fill);
    let messages = pane(
        Heading::new(Pane::Chat.title()),
        Scrollable::new(lines)
            .width(Length::Fill)
            .height(Length::Fill)
            .on_scroll(|o| ScrollMessages(o.relative_offset()).into())
            .id(Id::new(LINES)),
    );

    let message_input = Row::new()
        .push(
            TextInput::new(TextField::Message.placeholder(), &state.message)
                .id(Id::new(MESSAGE))
                .width(Length::Fill)
                .on_input(|i| MessageInput(i).into())
                .on_submit(Action::SendMessage.into()),
        )
        .push(hinted(
            Button::new(Action::SendMessage.label())
                .style(styling::plain)
                .on_press(Action::SendMessage.into()),
            Action::SendMessage,
        ))
        .spacing(gap::S);

    Column::new()
        .push(messages)
        .push(message_input)
        .spacing(gap::S)
        .width(Length::Fill)
        .into()
}

/// A line of the chat: when, then who if a user wrote it, then what. A
/// line too long for the pane goes on below what was said, not below the
/// time.
fn line<'a>(line: &'a ChatLine) -> Element<'a, Message> {
    let mut said: Vec<Span<'a>> = Vec::new();
    if let Some(author) = &line.author {
        let author = span(format!("{author}: "));
        said.push(match line.own {
            true => author.font(styling::BOLD),
            false => author,
        });
    }
    said.push(span(line.text.as_str()));
    Row::new()
        .push(Text::new(line.time.as_str()).style(styling::tone(Tone::Muted)))
        .push(
            rich_text(said)
                .style(styling::tone(line.tone))
                .width(Length::Fill),
        )
        .spacing(gap::S)
        .into()
}

#[derive(Debug, Clone)]
pub struct ChatWidgetState {
    lines: Vec<ChatLine>,
    message: String,
    offset: RelativeOffset,
}

impl Default for ChatWidgetState {
    fn default() -> Self {
        let offset = RelativeOffset {
            y: 1.0,
            ..Default::default()
        };
        Self {
            lines: Default::default(),
            message: Default::default(),
            offset,
        }
    }
}

impl ChatWidgetState {
    /// Shows the chat as core describes it.
    pub fn set_lines(&mut self, lines: Vec<ChatLine>) {
        self.lines = lines;
    }

    /// What is typed, if anything, which leaves the field empty.
    pub fn take_message(&mut self) -> Option<String> {
        let message = std::mem::take(&mut self.message);
        (!message.is_empty()).then_some(message)
    }

    pub fn snap(&self) -> Task<Message> {
        if self.offset.y == 1.0 {
            return iced::widget::operation::snap_to(Id::new(LINES), self.offset);
        }
        Task::none()
    }
}
