use ratatui::widgets::Clear;

use super::RenderHandler;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::settings::SettingsWidget;

#[derive(Debug, Clone, Copy)]
pub struct Settings;

impl RenderHandler for Settings {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        let area = app.settings_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(SettingsWidget {}, area, &mut app.settings_widget_state);
    }
}
