use niketsu_core::ui::{LibraryStatus, Pane, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{LineGauge, Padding, Paragraph, StatefulWidget, Widget};

use super::pane;
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

/// Shows the library: how many videos it holds, or how far its scan is.
pub struct DatabaseWidget;

#[derive(Debug, Clone)]
pub struct DatabaseWidgetState {
    status: LibraryStatus,
    theme: ThemeWrapper,
}

impl ThemedWidget for DatabaseWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl DatabaseWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            status: LibraryStatus::Ready { videos: 0 },
            theme: ThemeWrapper::new(theme),
        }
    }

    pub fn set_status(&mut self, status: LibraryStatus) {
        self.status = status;
    }
}

impl StatefulWidget for DatabaseWidget {
    type State = DatabaseWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let block = pane(Pane::Library.title(), &state.theme).padding(Padding::horizontal(1));
        let phrase = state.status.phrase();

        match state.status {
            // a scan is the exception, and the only time a gauge is drawn
            LibraryStatus::Scanning(percent) => LineGauge::default()
                .block(block)
                .ratio(f64::from(percent.min(100)) / 100.0)
                .label(phrase)
                .style(theme.base())
                .filled_style(theme.tone(Tone::Accent))
                .unfilled_style(theme.tone(Tone::Muted))
                .render(area, buf),
            LibraryStatus::Ready { .. } => Paragraph::new(phrase)
                .block(block)
                .style(theme.base())
                .render(area, buf),
        }
    }
}
