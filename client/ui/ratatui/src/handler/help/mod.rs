use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::help::HelpWidget;

#[derive(Debug, Clone, Copy)]
pub struct Help;

impl RenderHandler for Help {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.help_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(HelpWidget {}, area, &mut app.help_widget_state);
    }
}
