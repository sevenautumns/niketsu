//! The one place a button of the window is made (`clippy.toml` bans the
//! others): a control named by its action, whose hover says the keys that
//! trigger it where it stands, from the table of shortcuts; and a row of a
//! list, which a click picks.
//!
//! So a button cannot show a label but its action's, a hover cannot name a
//! key that does not work there, and a control with a key shows it.

use iced::widget::{Button, Container, Text, button, tooltip};
use iced::{Element, Length, Theme};
use niketsu_core::ui::Action;

use crate::message::Message;
use crate::perform::Place;
use crate::shortcuts;
use crate::styling::{self, space as gap};

type Style = fn(&Theme, button::Status) -> button::Style;

/// A button that does `action`, in `place`: the user is there while it
/// shows.
pub fn control(action: Action, place: Place) -> Control {
    Control {
        action,
        place,
        enabled: true,
        style: styling::plain,
        below: false,
        wide: false,
        sends: None,
    }
}

pub struct Control {
    action: Action,
    place: Place,
    enabled: bool,
    style: Style,
    below: bool,
    wide: bool,
    sends: Option<Message>,
}

impl Control {
    /// Sends `message` in place of its action: for what the action cannot
    /// carry, the row it is about.
    pub fn sends(mut self, message: impl Into<Message>) -> Self {
        self.sends = Some(message.into());
        self
    }

    /// Disabled unless `enabled`. Its hover still says its keys.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// One of the roles of `styling`; plain unless said.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Its hover shows below it, not above: for a control at the top of
    /// the window, where there is no room above.
    pub fn below(mut self) -> Self {
        self.below = true;
        self
    }

    /// As wide as where it stands, its label in the middle.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
}

impl<'a> From<Control> for Element<'a, Message> {
    fn from(control: Control) -> Self {
        let label = Text::new(control.action.label());
        let label = match control.wide {
            true => label.width(Length::Fill).center(),
            false => label,
        };
        let message = control.sends.unwrap_or(control.action.into());
        let mut button = button(label)
            .style(control.style)
            .on_press_maybe(control.enabled.then_some(message));
        if control.wide {
            button = button.width(Length::Fill);
        }
        hover(button, control.action, control.place, control.below)
    }
}

/// A control that is no button, a switch, that does `action` in `place`,
/// with the hover a button has.
pub fn keyed<'a>(
    control: impl Into<Element<'a, Message>>,
    action: Action,
    place: Place,
) -> Element<'a, Message> {
    hover(control, action, place, false)
}

/// `control`, and while the pointer rests on it the keys of `action` in
/// `place`, above it or `below`; nothing for an action without keys.
fn hover<'a>(
    control: impl Into<Element<'a, Message>>,
    action: Action,
    place: Place,
    below: bool,
) -> Element<'a, Message> {
    let Some(keys) = shortcuts::keys_in(action, place) else {
        return control.into();
    };
    let hint = Container::new(Text::new(keys))
        .padding(gap::XS)
        .style(styling::modal);
    let side = match below {
        true => tooltip::Position::Bottom,
        false => tooltip::Position::Top,
    };
    tooltip(control, hint, side).gap(gap::XS).into()
}

/// A row of a list: what it shows is `content`, and a click on it is the
/// list's to answer.
pub fn row<'a>(content: impl Into<Element<'a, Message>>) -> Button<'a, Message> {
    Button::new(content)
}
