use crossterm::event::KeyEvent;
use niketsu_core::config::Config;
use niketsu_core::ui::{Action, TextField, port_note, switch, typed_port};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::text::Line;
use ratatui::widgets::{StatefulWidget, Widget};

use super::{
    OverlayWidgetState, TextAreaWrapper, form_label, form_label_width, note_line, overlay, size,
};
use crate::keymap::Step;
use crate::theme::{ThemeSelection, ThemeWrapper, ThemedWidget};

pub struct SettingsWidget;

/// A field of the settings.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    #[default]
    Relay,
    Port,
    JoinOnStart,
    KeepSharing,
    Theme,
}

/// The fields of the form, from the top.
const FIELDS: [Field; 5] = [
    Field::Relay,
    Field::Port,
    Field::JoinOnStart,
    Field::KeepSharing,
    Field::Theme,
];

impl Field {
    /// What the form calls the field: the label of the action that sets it.
    const fn label(self) -> &'static str {
        match self {
            Field::Relay => TextField::Relay.label(),
            Field::Port => TextField::Port.label(),
            Field::JoinOnStart => Action::SetJoinOnStart.label(),
            Field::KeepSharing => Action::SetKeepSharing.label(),
            Field::Theme => Action::ChooseTheme.label(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsWidgetState {
    field: Field,
    relay: TextAreaWrapper,
    port: TextAreaWrapper,
    /// The relay and the port of the config the form was last given. A
    /// field that reads otherwise holds an edit.
    saved: (String, String),
    auto_connect: bool,
    auto_share: bool,
    theme: ThemeWrapper,
    theme_selection: ThemeSelection,
}

impl ThemedWidget for SettingsWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl SettingsWidgetState {
    pub fn new(config: &Config, theme_selection: &ThemeSelection) -> Self {
        let theme = theme_selection.theme();
        let mut state = Self {
            field: Field::default(),
            relay: TextAreaWrapper::default(),
            port: TextAreaWrapper::default(),
            saved: Default::default(),
            auto_connect: config.auto_connect,
            auto_share: config.auto_share,
            theme: ThemeWrapper::new(theme),
            theme_selection: theme_selection.clone(),
        };
        state.fill(config);
        state
    }

    /// Shows the settings of `config`, in place of whatever was typed.
    pub fn fill(&mut self, config: &Config) {
        self.saved = (config.relay.clone(), config.port.to_string());
        self.relay = TextAreaWrapper::filled(&self.saved.0);
        self.port = TextAreaWrapper::filled(&self.saved.1);
        self.auto_connect = config.auto_connect;
        self.auto_share = config.auto_share;
    }

    /// Takes over a config that changed while the form may be open: the
    /// switches, and a text field unless it holds an edit.
    pub fn follow(&mut self, config: &Config) {
        let saved = (config.relay.clone(), config.port.to_string());
        if self.relay.get_input() == self.saved.0 {
            self.relay = TextAreaWrapper::filled(&saved.0);
        }
        if self.port.get_input() == self.saved.1 {
            self.port = TextAreaWrapper::filled(&saved.1);
        }
        self.saved = saved;
        self.auto_connect = config.auto_connect;
        self.auto_share = config.auto_share;
    }

    pub fn set_theme_selection(&mut self, theme_selection: ThemeSelection) {
        self.theme_selection = theme_selection
    }

    /// The field the cursor is on.
    pub fn field(&self) -> Field {
        self.field
    }

    pub fn focus(&mut self, field: Field) {
        self.field = field;
    }

    pub fn previous_field(&mut self) {
        self.field = match self.field {
            Field::Relay => Field::Theme,
            Field::Port => Field::Relay,
            Field::JoinOnStart => Field::Port,
            Field::KeepSharing => Field::JoinOnStart,
            Field::Theme => Field::KeepSharing,
        }
    }

    pub fn next_field(&mut self) {
        self.field = match self.field {
            Field::Relay => Field::Port,
            Field::Port => Field::JoinOnStart,
            Field::JoinOnStart => Field::KeepSharing,
            Field::KeepSharing => Field::Theme,
            Field::Theme => Field::Relay,
        }
    }

    /// Steps on to the next theme, or back to the one before.
    pub fn step_theme(&mut self, step: Step) {
        self.theme_selection = match step {
            Step::Forward => self.theme_selection.next(),
            Step::Back => self.theme_selection.previous(),
        }
    }

    pub fn theme_selection(&self) -> ThemeSelection {
        self.theme_selection.clone()
    }

    pub fn toggle_join_on_start(&mut self) {
        self.auto_connect = !self.auto_connect;
    }

    pub fn toggle_keep_sharing(&mut self) {
        self.auto_share = !self.auto_share;
    }

    /// Types into the relay or the port, whichever the cursor is on.
    pub fn input(&mut self, key: KeyEvent) {
        match self.field {
            Field::Relay => {
                self.relay.input(key);
            }
            Field::Port => {
                self.port.input(key);
            }
            Field::JoinOnStart | Field::KeepSharing | Field::Theme => {}
        }
    }

    /// The two switches as the form has them: join on start, keep sharing.
    pub fn switches(&self) -> (bool, bool) {
        (self.auto_connect, self.auto_share)
    }

    /// The settings as entered, or `None` while the port is not a port.
    pub fn collect_input(&self) -> Option<(String, u16, bool, bool)> {
        let relay = self.relay.get_input();
        let port = typed_port(&self.port.get_input())?;
        Some((relay, port, self.auto_connect, self.auto_share))
    }
}

impl OverlayWidgetState for SettingsWidgetState {
    fn size(&self, room: Size) -> Size {
        size::form(room, FIELDS.len() as u16)
    }
}

impl StatefulWidget for SettingsWidget {
    type State = SettingsWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let mut outer_block = overlay(Action::OpenSettings.label(), theme);
        // while the port is not a port, Enter takes nothing over: core says why
        if let Some((note, tone)) = port_note(&state.port.get_input()) {
            outer_block = outer_block.title_bottom(note_line(note, tone, theme).left_aligned());
        }
        let rows = size::form_rows(outer_block.inner(area), FIELDS.len() as u16);
        outer_block.render(area, buf);

        let labels = FIELDS.map(Field::label);
        let width = form_label_width(&labels);
        for (field, row) in FIELDS.into_iter().zip(rows.iter()) {
            let on_it = field == state.field;
            let [label, value] =
                Layout::horizontal([Constraint::Length(width), Constraint::Min(0)]).areas(*row);
            form_label(field.label(), on_it, width.into(), theme).render(label, buf);

            // a switch and the theme say what they are set to; the relay
            // and the port are typed
            let set_to = |set_to: String| Line::styled(set_to, theme.base());
            match field {
                Field::Relay => state
                    .relay
                    .render(value, buf, theme, TextField::Relay, on_it),
                Field::Port => state.port.render(value, buf, theme, TextField::Port, on_it),
                Field::JoinOnStart => {
                    set_to(switch(state.auto_connect).to_string()).render(value, buf)
                }
                Field::KeepSharing => {
                    set_to(switch(state.auto_share).to_string()).render(value, buf)
                }
                Field::Theme => set_to(state.theme_selection.to_string()).render(value, buf),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use super::*;

    #[test]
    fn a_port_that_is_not_a_port_is_not_collected() {
        let config = Config::default();
        let mut state = SettingsWidgetState::new(&config, &ThemeSelection::default());
        assert_eq!(
            state.collect_input().map(|input| input.1),
            Some(config.port)
        );

        state.next_field();
        state.input(KeyCode::Char('x').into());
        assert_eq!(state.collect_input(), None);
    }

    #[test]
    fn the_theme_steps_on_and_back() {
        let mut state = SettingsWidgetState::new(&Config::default(), &ThemeSelection::default());
        let first = state.theme_selection().to_string();
        state.step_theme(Step::Forward);
        assert_ne!(state.theme_selection().to_string(), first);
        state.step_theme(Step::Back);
        assert_eq!(state.theme_selection().to_string(), first);
    }

    #[test]
    fn a_switch_takes_no_text() {
        let mut state = SettingsWidgetState::new(&Config::default(), &ThemeSelection::default());
        let before = state.collect_input();
        state.focus(Field::JoinOnStart);
        state.input(KeyCode::Char('x').into());
        assert_eq!(state.collect_input(), before);

        state.toggle_join_on_start();
        assert_ne!(state.collect_input(), before);
    }

    #[test]
    fn a_changed_config_is_followed_where_nothing_was_typed() {
        let config = Config::default();
        let mut state = SettingsWidgetState::new(&config, &ThemeSelection::default());
        // an edit of the relay; the port is as the config has it
        state.input(KeyCode::Char('x').into());
        let edited = format!("{}x", config.relay);

        let changed = Config {
            relay: "relay.example.org".to_string(),
            port: config.port + 1,
            auto_connect: !config.auto_connect,
            ..config.clone()
        };
        state.follow(&changed);
        assert_eq!(
            state.collect_input(),
            Some((
                edited,
                changed.port,
                changed.auto_connect,
                changed.auto_share
            ))
        );

        // filling drops the edit
        state.fill(&changed);
        assert_eq!(
            state.collect_input().map(|input| input.0),
            Some(changed.relay)
        );
    }

    #[test]
    fn a_port_above_the_range_is_not_collected() {
        let mut state = SettingsWidgetState::new(&Config::default(), &ThemeSelection::default());
        state.next_field();
        for _ in 0..8 {
            state.input(KeyCode::Char('9').into());
        }
        assert_eq!(state.collect_input(), None);
    }
}
