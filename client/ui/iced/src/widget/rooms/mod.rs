use iced::widget::{Column, Id, Row, Scrollable, Text};
use iced::{Element, Length};
use niketsu_core::ui::{Pane, RoomStatus, Tone, UserRow};

use super::{Heading, pane};
use crate::message::Message;
use crate::styling::{self, space as gap};

/// The id of what the users scroll in.
const ROWS: &str = "rooms";

pub fn view(state: &UsersWidgetState) -> Element<'_, Message> {
    let users = Column::with_children(state.rows.iter().map(user))
        .spacing(gap::XS)
        .width(Length::Fill);
    let heading = Heading::new(Pane::Users.title())
        .count(state.rows.len())
        .note(Some((state.room.phrase(), state.room.tone())));
    pane(
        heading,
        Scrollable::new(users)
            .id(Id::new(ROWS))
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .into()
}

/// A user of the room: the name, what marks them, `alice (you, host)`,
/// and at the end of the row whether they are ready.
fn user<'a>(row: &'a UserRow) -> Element<'a, Message> {
    let mut name = Row::new()
        .push(Text::new(row.name.as_str()))
        .width(Length::Fill);
    let markers: Vec<&str> = row.markers().collect();
    if !markers.is_empty() {
        let markers = format!(" ({})", markers.join(", "));
        name = name.push(Text::new(markers).style(styling::tone(Tone::Muted)));
    }
    Row::new()
        .push(name)
        .push(Text::new(row.status()).style(styling::tone(row.tone())))
        .spacing(gap::M)
        .padding(gap::XS)
        .into()
}

#[derive(Debug, Clone, Default)]
pub struct UsersWidgetState {
    rows: Vec<UserRow>,
    room: RoomStatus,
}

impl UsersWidgetState {
    /// Shows the users of the room as core describes them, and the room.
    pub fn set_users(&mut self, rows: Vec<UserRow>, room: RoomStatus) {
        self.rows = rows;
        self.room = room;
    }

    pub fn rows(&self) -> &[UserRow] {
        &self.rows
    }
}
