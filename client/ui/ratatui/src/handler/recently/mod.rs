use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::recently::RecentlyWidget;

#[derive(Debug, Clone, Copy)]
pub struct Recently;

impl RenderHandler for Recently {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.recently_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(RecentlyWidget, area, &mut app.recently_widget_state);
    }
}
