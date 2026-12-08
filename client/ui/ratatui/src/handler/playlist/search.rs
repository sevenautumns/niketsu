use ratatui::widgets::Clear;

use crate::handler::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::search::SearchWidget;

#[derive(Debug, Clone, Copy)]
pub struct PlaylistSearch;

impl RenderHandler for PlaylistSearch {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.playlist_search_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(
            SearchWidget::default(),
            area,
            &mut app.playlist_search_widget_state,
        );
    }
}
