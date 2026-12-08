use std::ops::RangeInclusive;

use iced::widget::{Button, Container, ProgressBar, Row, Text, space};
use iced::{Alignment, Element, Length, Padding};
use niketsu_core::ui::{Action, LibraryStatus, Pane};

use self::message::{DatabaseWidgetMessage, StartDbUpdate, StopDbUpdate};
use crate::message::Message;
use crate::styling::{self, space as gap, text_size};

pub mod message;

/// A scan is counted in percent.
const PERCENT: RangeInclusive<f32> = 0.0..=100.0;

/// The library in one row, without a frame: what it holds, or how far its
/// scan is, and the one thing to do about it. Its words stand where those
/// of the panes below it do.
pub fn view(state: &DatabaseWidgetState) -> Element<'_, Message> {
    let row = Row::new()
        .push(Text::new(Pane::Library.title()).size(text_size::HEADING))
        .push(Text::new(state.status.phrase()))
        .spacing(gap::M)
        .align_y(Alignment::Center);

    let (row, action, message): (_, _, DatabaseWidgetMessage) = match state.status {
        LibraryStatus::Scanning(percent) => {
            let bar = ProgressBar::new(PERCENT, f32::from(percent))
                .girth(text_size::BODY)
                .style(styling::progress);
            (row.push(bar), Action::StopScan, StopDbUpdate.into())
        }
        LibraryStatus::Ready { .. } => (
            row.push(space().width(Length::Fill)),
            Action::RescanLibrary,
            StartDbUpdate.into(),
        ),
    };
    let button = Button::new(action.label())
        .style(styling::plain)
        .on_press(message);

    let base: Element<'_, DatabaseWidgetMessage> = Container::new(row.push(button))
        .padding(Padding::ZERO.left(gap::S + styling::BORDER))
        .width(Length::Fill)
        .into();
    base.map(Message::from)
}

#[derive(Debug, Clone)]
pub struct DatabaseWidgetState {
    status: LibraryStatus,
}

impl Default for DatabaseWidgetState {
    fn default() -> Self {
        Self {
            status: LibraryStatus::Ready { videos: 0 },
        }
    }
}

impl DatabaseWidgetState {
    /// Shows the library as core describes it.
    pub fn set_status(&mut self, status: LibraryStatus) {
        self.status = status;
    }
}
