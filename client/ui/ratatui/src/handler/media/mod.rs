use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::media::MediaDirWidget;

#[derive(Debug, Clone, Copy)]
pub struct MediaDir;

impl RenderHandler for MediaDir {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.media_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(MediaDirWidget {}, area, &mut app.media_widget_state);
    }
}
