//! A name a list cuts, shown in full: of the row under the cursor of the
//! playlist or of a search, in a modal that lies on where it was asked
//! for, which is as it was when the modal is left.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Container, Row, Text};
use iced::{Alignment, Element};
use niketsu_core::ui::Action;

use crate::message::Message;
use crate::perform::Place;
use crate::styling::{self, space as gap, width};
use crate::widget::Heading;
use crate::widget::control::control;

pub fn view(name: &str) -> Element<'_, Message> {
    let top_row = Row::new()
        .push(Heading::new(Action::ShowFullName.label()).view())
        .push(control(Action::Back, Place::FullName))
        .spacing(gap::S)
        .align_y(Alignment::Center);
    // a name without a space in it is broken where it has to be
    let name = Text::new(name).wrapping(Wrapping::WordOrGlyph);
    let content = Column::new().push(top_row).push(name).spacing(gap::M);
    Container::new(content)
        .style(styling::modal)
        .padding(gap::M)
        .max_width(width::FORM)
        .into()
}
