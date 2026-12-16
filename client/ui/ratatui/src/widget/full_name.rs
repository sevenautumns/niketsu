use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::text::{Line, Text};
use ratatui::widgets::{StatefulWidget, Widget};

use crate::theme::Theme;
use crate::widget::{OverlayWidgetState, overlay, size};

pub struct FullNameWidget {
    pub theme: Theme,
}

#[derive(Debug, Default, Clone)]
pub struct FullNameWidgetState {
    name: String,
}

impl FullNameWidgetState {
    pub fn new(name: String) -> Self {
        Self { name }
    }

    pub fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

impl OverlayWidgetState for FullNameWidgetState {
    /// As wide as the name where the screen has the room, and as tall as
    /// the rows the name takes where it has not.
    fn size(&self, room: Size) -> Size {
        let width = size::text_width(room, size::width(&self.name));
        let rows = size::wrap(&self.name, size::text_cells(width));
        Size::new(width, size::text_height(rows.len()))
    }
}

impl StatefulWidget for FullNameWidget {
    type State = FullNameWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = self.theme;
        let frame = overlay(Action::ShowFullName.label(), theme);
        let inner = frame.inner(area);
        // the rows the overlay was sized by: its width is that of the area
        let rows = size::wrap(&state.name, size::text_cells(area.width));
        let name_area = size::text_area(inner, rows.len());
        let name = Text::from_iter(rows.into_iter().map(Line::raw)).style(theme.base());

        frame.render(area, buf);
        name.render(name_area, buf);
    }
}
