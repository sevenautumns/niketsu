use niketsu_core::ui::{Pane, TextField};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{StatefulWidget, Widget};
use tui_textarea::Input;

use super::{TextAreaWrapper, pane};
use crate::theme::ThemeWrapper;

#[derive(Debug, Clone)]
pub struct ChatInputWidget {
    pub theme: ThemeWrapper,
}

#[derive(Debug, Clone, Default)]
pub struct ChatInputWidgetState {
    input_field: TextAreaWrapper,
}

impl ChatInputWidgetState {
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
        let block = pane(Pane::Message.title(), &self.theme);
        let field = block.inner(area);
        block.render(area, buf);

        let typing = self.theme.entered();
        let theme = self.theme.inner();
        state
            .input_field
            .render(field, buf, theme, TextField::Message, typing);
    }
}
