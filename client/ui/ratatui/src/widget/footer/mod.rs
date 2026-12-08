use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Text;
use ratatui::widgets::{Paragraph, StatefulWidget, Widget};

use crate::keymap::{self, Context};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct FooterWidget;

#[derive(Debug, Clone, Default)]
pub struct FooterWidgetState {
    content: String,
    theme: ThemeWrapper,
    style: Style,
}

impl ThemedWidget for FooterWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl FooterWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            content: "".to_string(),
            theme: ThemeWrapper::new(theme),
            style: theme.base(),
        }
    }

    /// Shows the bindings of `context` that the keymap marks for the
    /// footer, each as its keys and the label of its action. `entered`
    /// says whether the user is inside a pane or the menu.
    pub fn set_content(&mut self, context: Context, entered: bool) {
        self.style = match entered {
            true => self.theme.highlight_fg(),
            false => self.theme.accent(),
        };
        self.content = keymap::bindings(context)
            .filter(|binding| binding.in_footer)
            .map(|binding| format!("{}: {}", binding.key_names("/"), binding.action.label()))
            .collect::<Vec<_>>()
            .join(", ");
    }
}

impl StatefulWidget for FooterWidget {
    type State = FooterWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let content = &state.content;
        let nav_description =
            Paragraph::new(Text::raw(format!("{}{}", " ", content))).style(state.style);
        nav_description.render(area, buf);
    }
}
