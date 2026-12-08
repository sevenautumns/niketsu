use crossterm::event::KeyEvent;
use niketsu_core::config::Config;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Text;
use ratatui::widgets::{Block, Borders, Paragraph, StatefulWidget, Widget};

use super::{OverlayWidgetState, TextAreaWrapper};
use crate::keymap::Step;
use crate::theme::{Theme, ThemeSelection, ThemeWrapper, ThemedWidget};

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
        self.relay = self.text_field("Relay", &self.saved.0);
        self.port = self.text_field("Port", &self.saved.1);
        self.auto_connect = config.auto_connect;
        self.auto_share = config.auto_share;
    }

    /// Takes over a config that changed while the form may be open: the
    /// switches, and a text field unless it holds an edit.
    pub fn follow(&mut self, config: &Config) {
        let saved = (config.relay.clone(), config.port.to_string());
        if self.relay.get_input() == self.saved.0 {
            self.relay = self.text_field("Relay", &saved.0);
        }
        if self.port.get_input() == self.saved.1 {
            self.port = self.text_field("Port", &saved.1);
        }
        self.saved = saved;
        self.auto_connect = config.auto_connect;
        self.auto_share = config.auto_share;
    }

    fn text_field(&self, title: &str, content: &str) -> TextAreaWrapper {
        let (title, content) = (title.to_string(), content.to_string());
        TextAreaWrapper::new(Some(title), Some(content), self.theme.inner(), true)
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
        let port = self.port.get_input().parse::<u16>().ok()?;
        Some((relay, port, self.auto_connect, self.auto_share))
    }
}

impl OverlayWidgetState for SettingsWidgetState {
    fn area(&self, r: Rect) -> Rect {
        self.default_area(r)
    }
}

impl StatefulWidget for SettingsWidget {
    type State = SettingsWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let options_block = Block::default()
            .title("Settings")
            .borders(Borders::ALL)
            .style(state.theme.style());

        let layout = Layout::default()
            .constraints(
                [
                    Constraint::Min(2),
                    Constraint::Length(3),
                    Constraint::Length(3),
                    Constraint::Length(3),
                    Constraint::Length(3),
                    Constraint::Length(3),
                ]
                .as_ref(),
            )
            .margin(1)
            .split(area);

        let auto_connect = create_bool_button(
            state.auto_connect,
            state.field == Field::JoinOnStart,
            "Auto connect",
            state.theme.inner(),
        );
        let auto_share = create_bool_button(
            state.auto_share,
            state.field == Field::KeepSharing,
            "Auto share",
            state.theme.inner(),
        );
        let theme = create_selection_button(
            state.theme_selection.to_string(),
            "Color scheme",
            state.field == Field::Theme,
            state.theme.inner(),
        );
        let relay_field = state
            .relay
            .with_style(state.theme.inner())
            .with_placeholder("Relay");
        let port_field = state
            .port
            .with_style(state.theme.inner())
            .with_placeholder("Port");

        let block_style = state.theme.highlight_fg();
        let cursor_style = state.theme.highlight();
        match state.field {
            Field::Relay => relay_field.highlight(block_style, cursor_style),
            Field::Port => port_field.highlight(block_style, cursor_style),
            _ => {}
        }

        options_block.render(area, buf);
        relay_field.render(layout[1], buf);
        port_field.render(layout[2], buf);
        auto_connect.render(layout[3], buf);
        auto_share.render(layout[4], buf);
        theme.render(layout[5], buf);
    }
}

fn create_bool_button<'a>(
    condition: bool,
    highlight: bool,
    title: &'a str,
    theme: Theme,
) -> Paragraph<'a> {
    let mut block = Block::default().title(title).borders(Borders::ALL);
    if highlight {
        block = block.border_style(theme.highlight_fg());
    }

    match condition {
        true => {
            block = block.style(theme.base().green());
            Paragraph::new(Text::raw("On")).block(block)
        }
        false => {
            block = block.style(theme.base().red());
            Paragraph::new(Text::raw("Off")).block(block)
        }
    }
}

fn create_selection_button<'a>(
    name: String,
    title: &'a str,
    highlight: bool,
    theme: Theme,
) -> Paragraph<'a> {
    let mut block = Block::default().title(title).borders(Borders::ALL);
    if highlight {
        block = block.style(theme.highlight_fg());
    } else {
        block = block.style(theme.base());
    }
    Paragraph::new(Text::raw(name)).block(block)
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
