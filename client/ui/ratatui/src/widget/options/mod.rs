use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, StatefulWidget, Widget};

use super::size::{Anchor, BORDERS};
use super::{OverlayWidgetState, overlay};
use crate::keymap::{self, Context};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct OptionsWidget;

/// What stands between two keys of an entry.
const KEYS: &str = "/";

/// The free cells between the keys of an entry and its action.
const COLUMN_GAP: usize = 2;

#[derive(Debug, Default, Clone)]
pub struct OptionsWidgetState {
    theme: ThemeWrapper,
    options: Text<'static>,
    /// As wide as the widest entry and as tall as there are entries, and
    /// the border.
    size: Size,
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
        // the labels start in one column, behind the widest keys
        let keys = |binding: &keymap::Binding| binding.key_names(KEYS);
        let widest = keymap::listed(Context::Menu)
            .map(|binding| keys(binding).chars().count())
            .max()
            .unwrap_or(0);
        let column = widest + COLUMN_GAP;
        let entry = |binding: &keymap::Binding| {
            let (keys, label) = (keys(binding), binding.action.label());
            Line::from(format!(" {keys:<column$}{label} "))
        };
        let options = Text::from_iter(keymap::listed(Context::Menu).map(entry));
        let cells = |cells: usize| u16::try_from(cells).unwrap_or(u16::MAX);
        let size = Size::new(
            cells(options.width()).saturating_add(BORDERS),
            cells(options.height()).saturating_add(BORDERS),
        );
        Self {
            theme: ThemeWrapper::new(theme),
            options,
            size,
        }
    }
}

impl OverlayWidgetState for OptionsWidgetState {
    fn size(&self, _room: Size) -> Size {
        self.size
    }

    fn anchor(&self) -> Anchor {
        Anchor::LowerRight
    }
}

impl StatefulWidget for OptionsWidget {
    type State = OptionsWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let options_overlay = Paragraph::new(state.options.clone())
            .style(theme.base())
            .block(overlay(Action::OpenMenu.label(), theme));

        options_overlay.render(area, buf);
    }
}
