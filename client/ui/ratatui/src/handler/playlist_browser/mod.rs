use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::playlist_browser::PlaylistBrowserWidget;

#[derive(Debug, Clone, Copy)]
pub struct PlaylistBrowserOverlay;

impl RenderHandler for PlaylistBrowserOverlay {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.playlist_browser_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(
            PlaylistBrowserWidget {},
            area,
            &mut app.playlist_browser_widget_state,
        );
    }
}
