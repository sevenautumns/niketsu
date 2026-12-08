use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::search::SearchWidget;

#[derive(Debug, Clone, Copy)]
pub struct BrowserSearch;

impl RenderHandler for BrowserSearch {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.browser_search_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(
            SearchWidget::default(),
            area,
            &mut app.browser_search_widget_state,
        );
    }
}
