use niketsu_core::ui::TextField;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, StatefulWidget, Widget};
use tui_textarea::Input;

use super::TextAreaWrapper;
use crate::keymap::command_line_prompt;
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct CommandInputWidget;

#[derive(Debug, Clone)]
pub struct CommandInputWidgetState {
    input_field: TextAreaWrapper,
    active: bool,
    theme: ThemeWrapper,
}

impl ThemedWidget for CommandInputWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl CommandInputWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            input_field: TextAreaWrapper::default(),
            theme: ThemeWrapper::new(theme),
            active: false,
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    pub fn input(&mut self, event: impl Into<Input>) {
        self.input_field.input(event);
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    pub fn reset(&mut self) {
        self.input_field = TextAreaWrapper::default();
        self.active = false;
    }
}

impl StatefulWidget for CommandInputWidget {
    type State = CommandInputWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let prompt = match state.active {
            true => command_line_prompt(),
            false => String::new(),
        };
        let width = Line::raw(prompt.as_str()).width() as u16;
        let [prompt_area, input] =
            Layout::horizontal([Constraint::Length(width), Constraint::Min(0)]).areas(area);

        Paragraph::new(prompt)
            .style(theme.base())
            .render(prompt_area, buf);
        state
            .input_field
            .render(input, buf, theme, TextField::CommandLine, state.active);
    }
}
