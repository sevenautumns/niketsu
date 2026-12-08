use crossterm::event::KeyEvent;
use niketsu_core::config::Config;
use niketsu_core::ui::{Action, TextField};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::{StatefulWidget, Widget};

use super::{OverlayWidgetState, TextAreaWrapper, form_label, form_label_width, overlay};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct LoginWidget;

/// The fields of the form, from the top.
const FIELDS: [TextField; 3] = [TextField::Username, TextField::Room, TextField::Password];

/// The form a room is joined with: a row for the username, the room and
/// its password.
#[derive(Debug, Clone)]
pub struct LoginWidgetState {
    /// The field the cursor is on, as its place in [`FIELDS`].
    current: usize,
    /// What each of [`FIELDS`] holds.
    fields: [TextAreaWrapper; 3],
    theme: ThemeWrapper,
}

impl ThemedWidget for LoginWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl LoginWidgetState {
    pub fn new(config: &Config, theme: Theme) -> Self {
        Self {
            current: 0,
            fields: [
                TextAreaWrapper::filled(&config.username),
                TextAreaWrapper::filled(&config.room),
                TextAreaWrapper::filled(&config.password).masked(),
            ],
            theme: ThemeWrapper::new(theme),
        }
    }

    pub fn previous_state(&mut self) {
        self.current = (self.current + FIELDS.len() - 1) % FIELDS.len();
    }

    pub fn next_state(&mut self) {
        self.current = (self.current + 1) % FIELDS.len();
    }

    /// The room, its password and the username, as typed.
    pub fn collect_input(&self) -> (String, String, String) {
        let [username, room, password] = &self.fields;
        (room.get_input(), password.get_input(), username.get_input())
    }

    pub fn input(&mut self, key: KeyEvent) {
        self.fields[self.current].input(key);
    }
}

impl OverlayWidgetState for LoginWidgetState {
    fn area(&self, r: Rect) -> Rect {
        self.form_area(r, FIELDS.len() as u16)
    }
}

impl StatefulWidget for LoginWidget {
    type State = LoginWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let outer_block = overlay(Action::JoinRoom.label(), theme);
        let rows =
            Layout::vertical(FIELDS.map(|_| Constraint::Length(1))).split(outer_block.inner(area));
        outer_block.render(area, buf);

        let labels = FIELDS.map(TextField::label);
        let width = form_label_width(&labels);
        for (index, (field, row)) in FIELDS.into_iter().zip(rows.iter()).enumerate() {
            let on_it = index == state.current;
            let [label, value] =
                Layout::horizontal([Constraint::Length(width), Constraint::Min(0)]).areas(*row);
            form_label(field.label(), on_it, width.into(), theme).render(label, buf);
            state.fields[index].render(value, buf, theme, field, on_it);
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use super::*;

    fn form() -> LoginWidgetState {
        let config = Config {
            username: "alice".into(),
            room: "lounge".into(),
            password: "secret".to_string(),
            ..Default::default()
        };
        LoginWidgetState::new(&config, Theme::default())
    }

    fn typed(form: &LoginWidgetState) -> (String, String, String) {
        form.collect_input()
    }

    #[test]
    fn the_form_is_filled_from_the_config_and_opens_on_the_username() {
        let mut form = form();
        let filled = ("lounge".into(), "secret".into(), "alice".into());
        assert_eq!(typed(&form), filled);

        form.input(KeyCode::Char('x').into());
        assert_eq!(typed(&form).2, "alicex");
    }

    #[test]
    fn the_cursor_goes_round_the_fields() {
        let mut form = form();
        form.previous_state();
        form.input(KeyCode::Char('x').into());
        assert_eq!(typed(&form).1, "secretx");

        form.next_state();
        form.next_state();
        form.input(KeyCode::Char('y').into());
        assert_eq!(typed(&form).0, "loungey");
    }
}
