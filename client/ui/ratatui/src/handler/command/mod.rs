use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};

use super::RenderHandler;
use crate::view::App;
use crate::widget::command::{CommandInputWidget, CompletionWidget};

#[derive(Debug, Clone, Copy)]
pub struct Command;

impl RenderHandler for Command {
    /// The line in place of the footer, and above it what fits what is
    /// typed.
    fn render(&self, frame: &mut Frame, app: &mut App) {
        let area = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(0), Constraint::Length(1)].as_ref())
            .split(frame.area());

        let state = &mut app.command_input_widget_state;
        if let Some(list) = state.list_area(frame.area()) {
            frame.render_stateful_widget(CompletionWidget, list, state);
        }
        frame.render_stateful_widget(CommandInputWidget {}, area[1], state);
    }
}
