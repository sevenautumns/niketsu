use iced::widget::{Column, Container, Row, Text, center, mouse_area, opaque, space, stack};
use iced::{Alignment, Element, Length};
use niketsu_core::ui::{Action, Tone};

use crate::message::Message;
use crate::styling::{self, space as gap, text_size};

pub mod browse;
pub mod chat;
#[allow(clippy::disallowed_methods)]
pub mod control;
pub mod cut;
pub mod database;
pub mod full_name;
pub mod help;
pub mod operation;
pub mod playlist;
pub mod rooms;
pub mod search;
pub mod settings;

/// Lays an optional modal centered on top of `base`, blocking
/// interaction with `base`, which is dimmed behind it. A click next to the modal leaves it, as its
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
                mouse_area(
                    center(opaque(content))
                        .padding(gap::L)
                        .style(styling::backdrop),
                )
                .on_press(Action::Back.into()),
            ))
            .into(),
        None => layers.into(),
    }
}

/// What a pane says above its content: its title, how many rows it
/// holds if it counts them, and on the right the notes for what is not the
/// normal state.
pub struct Heading<'a> {
    pub title: &'a str,
    pub count: Option<usize>,
    pub notes: Vec<(String, Tone)>,
}

impl<'a> Heading<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            count: None,
            notes: Vec::new(),
        }
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Adds `note` after those added before, if there is one.
    pub fn note(mut self, note: Option<(impl Into<String>, Tone)>) -> Self {
        self.notes
            .extend(note.map(|(note, tone)| (note.into(), tone)));
        self
    }

    fn view<Message: 'a>(self) -> Row<'a, Message> {
        let mut heading = Row::new()
            .push(Text::new(self.title).size(text_size::HEADING))
            .spacing(gap::S)
            .align_y(Alignment::Center);
        if let Some(count) = self.count {
            let count = Text::new(format!("({count})")).style(styling::modal_tone(Tone::Muted));
            heading = heading.push(count);
        }
        let notes = self
            .notes
            .into_iter()
            .map(|(note, tone)| Text::new(note).style(styling::modal_tone(tone)).into());
        heading
            .push(space().width(Length::Fill))
            .push(Row::with_children(notes).spacing(gap::M))
    }
}

/// A pane of the main window: a frame, the heading on a band of its own,
/// and below it the content, which takes the room that is left.
pub fn pane<'a, Message: 'a>(
    heading: Heading<'a>,
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    Container::new(
        Column::new()
            .push(
                Container::new(heading.view())
                    .style(styling::heading)
                    .padding([gap::XS, gap::S]),
            )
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
