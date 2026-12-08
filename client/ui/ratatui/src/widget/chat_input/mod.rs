use niketsu_core::ui::{Pane, TextField};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{StatefulWidget, Widget};
use tui_textarea::Input;

use super::{TextAreaWrapper, pane};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

#[derive(Debug, Default, Clone)]
pub struct ChatInputWidget;

#[derive(Debug, Clone)]
pub struct ChatInputWidgetState {
    input_field: TextAreaWrapper,
    theme: ThemeWrapper,
}

impl ThemedWidget for ChatInputWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl ChatInputWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme: ThemeWrapper::new(theme),
            input_field: TextAreaWrapper::default(),
        }
    }

    pub fn input(&mut self, event: impl Into<Input>) {
        self.input_field.input(event);
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    pub fn reset(&mut self) {
        self.input_field = TextAreaWrapper::default();
    }
}

impl StatefulWidget for ChatInputWidget {
    type State = ChatInputWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let block = pane(Pane::Message.title(), &state.theme);
        let field = block.inner(area);
        block.render(area, buf);

        let typing = state.theme.entered();
        let theme = state.theme.inner();
        state
            .input_field
            .render(field, buf, theme, TextField::Message, typing);
    }
}
