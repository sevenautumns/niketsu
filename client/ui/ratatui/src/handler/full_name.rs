use ratatui::widgets::Clear;

use crate::handler::{OverlayState, RenderHandler};
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::full_name::FullNameWidget;

/// A name of a list shown in full, on the overlay of that list if it has
/// one: the list stays as it was beneath, and Back goes back to it.
#[derive(Debug, Clone)]
pub struct FullName {
    pub beneath: Option<Box<OverlayState>>,
}

impl RenderHandler for FullName {
    fn render(&self, frame: &mut ratatui::Frame, app: &mut App) {
        if let Some(beneath) = &self.beneath {
            beneath.render(frame, app);
        }
        let area = app.full_name_widget_state.area(frame.area());
        frame.render_widget(Clear, area);
        frame.render_stateful_widget(FullNameWidget {}, area, &mut app.full_name_widget_state);
    }
}
