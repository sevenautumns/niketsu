use ratatui::widgets::Clear;

use crate::handler::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::playlist::video_overlay::VideoNameWidget;

#[derive(Debug, Clone, Copy)]
pub struct VideoName;

impl RenderHandler for VideoName {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.video_name_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(VideoNameWidget {}, area, &mut app.video_name_widget_state);
    }
}
