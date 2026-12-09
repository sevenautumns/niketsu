//! The help: every action the window offers, where it is offered, what it
//! does, and what triggers it besides its control. Nothing here is written
//! by hand: the rows and their inputs come from the table of
//! [`shortcuts`](crate::shortcuts), the words from the actions.

use iced::widget::{Button, Column, Container, Row, Scrollable, Text};
use iced::{Alignment, Element, Length};
use niketsu_core::ui::{Action, Tone};

use crate::message::Message;
use crate::shortcuts::{Binding, Section};
use crate::styling::{self, space as gap, text_size, width};

/// What stands between two inputs of a binding.
const INPUTS: &str = ", ";

pub fn open_button() -> Element<'static, Message> {
    Button::new(Action::OpenHelp.label())
        .on_press(Action::OpenHelp.into())
        .style(styling::plain)
        .into()
}

/// An action as the help lists it: its name, as its control says it, what
/// it does, and at the end of the row what else triggers it.
fn binding(binding: &Binding) -> Element<'static, Message> {
    let action = binding.action;
    Row::new()
        .push(Text::new(action.label()).width(width::LABEL))
        .push(
            Text::new(action.description())
                .style(styling::tone(Tone::Muted))
                .width(Length::Fill),
        )
        .push(Text::new(binding.input_names(INPUTS)).width(width::LABEL))
        .spacing(gap::M)
        .into()
}

/// A part of the window, and under its name what is offered there.
fn section(section: Section) -> Element<'static, Message> {
    let bindings = section.bindings().map(binding);
    Column::new()
        .push(Text::new(section.title()).size(text_size::HEADING))
        .push(Column::with_children(bindings).spacing(gap::S))
        .spacing(gap::M)
        .into()
}

pub fn view() -> Element<'static, Message> {
    let title = Row::new()
        .push(
            Text::new(Action::OpenHelp.label())
                .size(text_size::TITLE)
                .width(Length::Fill),
        )
        .push(
            Button::new(Action::Back.label())
                .style(styling::plain)
                .on_press(Action::Back.into()),
        )
        .spacing(gap::S)
        .align_y(Alignment::Center);
    let sections = Section::ALL.iter().copied().map(section);
    let sections = Column::with_children(sections)
        .spacing(gap::L)
        .width(Length::Fill);
    let help = Column::new()
        .push(title)
        .push(Scrollable::new(sections).spacing(gap::S))
        .spacing(gap::L)
        .padding(gap::M);

    Container::new(help)
        .style(styling::modal)
        .padding(gap::M)
        .into()
}
