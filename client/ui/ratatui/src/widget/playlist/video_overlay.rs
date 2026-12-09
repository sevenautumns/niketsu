use niketsu_core::ui::Action;
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::text::{Line, Text};
use ratatui::widgets::{StatefulWidget, Widget};

use crate::theme::{Theme, ThemeWrapper, ThemedWidget};
use crate::widget::{OverlayWidgetState, overlay, size};

pub struct VideoNameWidget;

#[derive(Debug, Default, Clone)]
pub struct VideoNameWidgetState {
    name: String,
    theme: ThemeWrapper,
}

impl ThemedWidget for VideoNameWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl VideoNameWidgetState {
    pub fn new(name: String, theme: Theme) -> Self {
        Self {
            name,
            theme: ThemeWrapper::new(theme),
        }
    }

    pub fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

impl OverlayWidgetState for VideoNameWidgetState {
    /// As wide as the name where the screen has the room, and as tall as
    /// the rows the name takes where it has not.
    fn size(&self, room: Size) -> Size {
        let width = size::text_width(room, size::width(&self.name));
        let rows = size::wrap(&self.name, size::text_cells(width));
        Size::new(width, size::text_height(rows.len()))
    }
}

impl StatefulWidget for VideoNameWidget {
    type State = VideoNameWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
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
