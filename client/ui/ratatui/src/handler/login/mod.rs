use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::login::LoginWidget;

#[derive(Debug, Clone, Copy)]
pub struct Login;

impl RenderHandler for Login {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.login_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(LoginWidget {}, area, &mut app.login_widget_state);
    }
}
