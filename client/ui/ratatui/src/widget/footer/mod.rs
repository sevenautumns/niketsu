use std::time::{Duration, Instant};

use niketsu_core::ui::Tone;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, StatefulWidget, Widget};

use crate::keymap::{self, Context, command_line_prompt};
use crate::theme::{Theme, ThemeWrapper, ThemedWidget};

pub struct FooterWidget;

/// How long the footer says that a line of the command line ran.
const RAN: Duration = Duration::from_millis(800);
/// How long it says why one did not.
const FAILED: Duration = Duration::from_secs(2);

/// What the footer says for a while of a line of the command line that
/// was confirmed: the prompt and the line, or why it did not run, as one
/// tile in the tone of how it went, so that it is not missed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    tone: Tone,
    text: String,
    lasts: Duration,
}

impl Feedback {
    /// `line` ran.
    pub fn ran(line: &str) -> Self {
        Self {
            tone: Tone::Good,
            text: line.to_string(),
            lasts: RAN,
        }
    }

    /// A line did not run, for `why`.
    pub fn failed(why: String) -> Self {
        Self {
            tone: Tone::Warning,
            text: why,
            lasts: FAILED,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FooterWidgetState {
    content: String,
    /// What it says in place of the bindings, until when.
    feedback: Option<(Feedback, Instant)>,
    theme: ThemeWrapper,
}

impl ThemedWidget for FooterWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl FooterWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            content: "".to_string(),
            feedback: None,
            theme: ThemeWrapper::new(theme),
        }
    }

    /// Shows the bindings of `context` that the keymap marks for the
    /// footer, each as its keys and the label of its action.
    pub fn set_content(&mut self, context: Context) {
        self.content = keymap::bindings(context)
            .filter(|binding| binding.in_footer)
            .map(|binding| format!("{}: {}", binding.key_names("/"), binding.action.label()))
            .collect::<Vec<_>>()
            .join(", ");
    }
}

impl Feedback {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn tone(&self) -> Tone {
        self.tone
    }
}

impl FooterWidgetState {
    /// Says `feedback` for as long as it lasts.
    pub fn show(&mut self, feedback: Feedback) {
        let until = Instant::now() + feedback.lasts;
        self.feedback = Some((feedback, until));
    }

    /// What it says now in place of the bindings, if anything.
    pub fn feedback(&self) -> Option<&Feedback> {
        let (feedback, until) = self.feedback.as_ref()?;
        (Instant::now() < *until).then_some(feedback)
    }

    /// Forgets what it said once its time is over, at `now`: whether it
    /// did, so that the screen is drawn anew.
    pub fn expire(&mut self, now: Instant) -> bool {
        let over = self
            .feedback
            .as_ref()
            .is_some_and(|(_, until)| now >= *until);
        if over {
            self.feedback = None;
        }
        over
    }
}

impl StatefulWidget for FooterWidget {
    type State = FooterWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        if let Some(feedback) = state.feedback() {
            let theme = state.theme.inner();
            let tile = theme.tone(feedback.tone).add_modifier(Modifier::REVERSED);
            let line = Line::from(vec![Span::styled(
                format!("{} {}", command_line_prompt(), feedback.text),
                tile,
            )]);
            line.render(area, buf);
            return;
        }
        let content = &state.content;
        let nav_description =
            Paragraph::new(Text::raw(format!("{}{}", " ", content))).style(state.theme.base());
        nav_description.render(area, buf);
    }
}
