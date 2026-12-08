use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, Paragraph, StatefulWidget, Widget};

use super::OverlayWidgetState;
use crate::keymap::{self, Context};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct OptionsWidget;

// width and height depend on the widest entry and the number of items
#[derive(Debug, Default, Clone)]
pub struct OptionsWidgetState {
    theme: ThemeWrapper,
    options: Text<'static>,
    width: usize,
    height: usize,
}

impl ThemedWidget for OptionsWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl OptionsWidgetState {
    /// The menu lists what the keymap binds in it: a key, and the label of
    /// the action it triggers.
    pub fn new(theme: Theme) -> Self {
        let entry = |binding: &keymap::Binding| {
            let keys = binding.key_names("/");
            Line::from(format!(" {keys:<6}{} ", binding.action.label()))
        };
        let options = Text::from_iter(keymap::listed(Context::Menu).map(entry));
        // a border on each side
        let width = options.width().saturating_add(2);
        let height = options.height().saturating_add(2);
        Self {
            theme: ThemeWrapper::new(theme),
            options,
            width,
            height,
        }
    }
}

impl OverlayWidgetState for OptionsWidgetState {
    fn area(&self, r: Rect) -> Rect {
        let [area] = Layout::vertical([Constraint::Length(self.height as u16)])
            .flex(Flex::End)
            .areas(r);

        let [popup_layout] = Layout::horizontal([Constraint::Length(self.width as u16)])
            .flex(Flex::End)
            .areas(area);
        popup_layout
    }
}

impl StatefulWidget for OptionsWidget {
    type State = OptionsWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let options_block = Block::default()
            .title(Action::OpenMenu.label())
            .borders(Borders::ALL);

        let options_overlay = Paragraph::new(state.options.clone())
            .style(state.theme.style())
            .block(options_block);

        options_overlay.render(area, buf);
    }
}
