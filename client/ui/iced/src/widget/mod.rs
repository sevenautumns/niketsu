use iced::widget::{
    Column, Container, Row, Text, center, mouse_area, opaque, space, stack, tooltip,
};
use iced::{Alignment, Element, Length};
use niketsu_core::ui::{Action, Tone};

use crate::message::Message;
use crate::shortcuts;
use crate::styling::{self, space as gap, text_size, width};

pub mod chat;
pub mod database;
pub mod help;
pub mod operation;
pub mod playlist;
pub mod rooms;
pub mod search;
pub mod settings;

/// `control`, and while the pointer rests on it, what its action does and
/// the keys that trigger it, from the table of shortcuts. Shown as well
/// while the control is disabled, so that a user learns what it is for.
pub fn hinted<'a>(
    control: impl Into<Element<'a, Message>>,
    action: Action,
) -> Element<'a, Message> {
    let mut hint = Column::new()
        .push(Text::new(action.description()))
        .spacing(gap::XS)
        .max_width(width::HINT);
    if let Some(keys) = shortcuts::keys_of(action) {
        hint = hint.push(Text::new(keys).style(styling::tone(Tone::Muted)));
    }
    let hint = Container::new(hint).padding(gap::S).style(styling::modal);
    tooltip(control, hint, tooltip::Position::Bottom)
        .gap(gap::XS)
        .into()
}

/// Lays an optional modal centered on top of `base`, blocking
/// interaction with `base`. A click next to the modal leaves it, as its
/// button to go back does. The stack is kept even without a modal, so
/// that opening one doesn't change the shape of the widget tree (which
/// would reset widget state such as scroll positions in `base`).
pub fn modal<'a>(
    base: Element<'a, Message>,
    overlay: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let layers = stack![base];
    match overlay {
        Some(content) => layers
            .push(opaque(
                mouse_area(center(opaque(content)).padding(gap::L)).on_press(Action::Back.into()),
            ))
            .into(),
        None => layers.into(),
    }
}

/// What a pane says above its content: its title, how many rows it
/// holds if it counts them, and on the right a note for what is not the
/// normal state.
pub struct Heading<'a> {
    pub title: &'a str,
    pub count: Option<usize>,
    pub note: Option<(String, Tone)>,
}

impl<'a> Heading<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            count: None,
            note: None,
        }
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    pub fn note(mut self, note: Option<(impl Into<String>, Tone)>) -> Self {
        self.note = note.map(|(note, tone)| (note.into(), tone));
        self
    }

    fn view<Message: 'a>(self) -> Row<'a, Message> {
        let mut heading = Row::new()
            .push(Text::new(self.title).size(text_size::HEADING))
            .spacing(gap::S)
            .align_y(Alignment::Center);
        if let Some(count) = self.count {
            let count = Text::new(format!("({count})")).style(styling::tone(Tone::Muted));
            heading = heading.push(count);
        }
        heading = heading.push(space().width(Length::Fill));
        if let Some((note, tone)) = self.note {
            heading = heading.push(Text::new(note).style(styling::tone(tone)));
        }
        heading
    }
}

/// A pane of the main window: a frame, the heading, and below it the
/// content, which takes the room that is left.
pub fn pane<'a, Message: 'a>(
    heading: Heading<'a>,
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    Container::new(
        Column::new()
            .push(heading.view())
            .push(content)
            .spacing(gap::S)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .style(styling::pane)
    .padding(gap::S)
    .width(Length::Fill)
    .height(Length::Fill)
}
