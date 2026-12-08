use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::options::OptionsWidget;

#[derive(Debug, Clone, Copy)]
pub struct Options;

impl RenderHandler for Options {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.options_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(OptionsWidget {}, area, &mut app.options_widget_state);
    }
}
