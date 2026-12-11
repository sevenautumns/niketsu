use std::time::SystemTime;

use delegate::delegate;
use niketsu_core::file_database::FileStore;
use niketsu_core::playlist::Video;
use niketsu_core::ui::{Action, Listed, Timespan, Tone, recently_added};
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::text::Line;
use ratatui::widgets::{List, ListItem, StatefulWidget};

use super::cut::{self, behind_cursor};
use super::nav::ListNavigationState;
use super::size::Span;
use super::{
    OverlayWidgetState, count_line, cut_off_line, note_line, overlay, render_nothing_listed,
};
use crate::keymap::Step;
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

/// The time span `step` leads to from `timespan`: on from the longest it
/// is the shortest, and the other way round.
fn stepped(timespan: Timespan, step: Step) -> Timespan {
    let all = Timespan::ALL;
    let at = all.iter().position(|span| *span == timespan).unwrap_or(0);
    let to = match step {
        Step::Forward => at + 1,
        Step::Back => at + all.len() - 1,
    };
    all[to % all.len()]
}

#[derive(Debug, Default, Clone)]
pub struct RecentlyWidget;

#[derive(Debug, Default, Clone)]
pub struct RecentlyWidgetState {
    timespan: Timespan,
    file_database: FileStore,
    recent_videos: Vec<Video>,
    nav_state: ListNavigationState,
    theme: ThemeWrapper,
}

impl ThemedWidget for RecentlyWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl RecentlyWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme: ThemeWrapper::new(theme),
            ..Default::default()
        }
    }

    /// Steps on to the next time span, or back to the one before.
    pub fn step_timespan(&mut self, step: Step) {
        self.timespan = stepped(self.timespan, step);
        self.nav_state.reset_offset();
        self.update_database()
    }

    /// Shows the videos of `timespan`.
    pub fn set_timespan(&mut self, timespan: Timespan) {
        self.timespan = timespan;
        self.nav_state.reset_offset();
        self.update_database()
    }

    /// Shows the videos anew: as of now, the cursor on the first of them,
    /// nothing else selected. The time span stays as it was picked.
    pub fn open(&mut self) {
        self.select(Some(0));
        self.update_database()
    }

    pub fn set_file_database(&mut self, file_database: FileStore) {
        self.file_database = file_database;
        self.update_database()
    }

    fn update_database(&mut self) {
        self.recent_videos = self.filter_file_database();
        self.nav_state.set_list_len(self.len());
        if self.len() > 0 && self.selected().is_none_or(|size| size >= self.len()) {
            self.select(Some(0));
        }
    }

    /// The recently added videos as of now, which core picks out.
    fn filter_file_database(&self) -> Vec<Video> {
        recently_added(&self.file_database, self.timespan, SystemTime::now())
    }

    fn len(&self) -> usize {
        self.recent_videos.len()
    }

    pub fn get_selected(&mut self) -> Option<Vec<Video>> {
        let rows = self.nav_state.selection_range()?;
        Some(self.recent_videos.get(rows)?.to_vec())
    }

    /// The name of the video under the cursor.
    pub fn name_under_cursor(&self) -> Option<String> {
        let video = self.recent_videos.get(self.selected()?)?;
        Some(video.as_str().to_string())
    }

    /// The list the cursor moves in.
    pub fn nav(&mut self) -> &mut ListNavigationState {
        &mut self.nav_state
    }

    delegate! {
        to self.nav_state {
            pub fn increase_selection_offset(&mut self);
            pub fn selected(&self) -> Option<usize>;
            pub fn select(&mut self, index: Option<usize>);
        }
    }
}

impl OverlayWidgetState for RecentlyWidgetState {
    fn size(&self, room: Size) -> Size {
        Size::new(Span::WIDE.of(room.width), Span::TALL.of(room.height))
    }
}

impl StatefulWidget for RecentlyWidget {
    type State = RecentlyWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();

        let nav = &state.nav_state;
        let style = |index: usize| match nav.selects(index) {
            true => theme.cursor(),
            false => theme.base(),
        };
        let timespan = note_line(state.timespan.label(), Tone::Muted, theme);
        let block = overlay(Action::ShowRecentlyAdded.title(), theme)
            .title_top(timespan.right_aligned())
            .title_bottom(cut_off_line(state.len(), theme))
            .title_bottom(count_line(state.len(), theme));
        let rows = block.inner(area);
        let recently_added: Vec<ListItem> = state
            .recent_videos
            .iter()
            .enumerate()
            .map(|(index, video)| {
                let name = Line::styled(video.as_str(), style(index));
                ListItem::new(cut::fit(name, behind_cursor(rows)))
            })
            .collect();

        let video_list = List::new(recently_added)
            .block(block)
            .highlight_symbol(CURSOR)
            .highlight_style(theme.cursor());

        state.nav_state.render(video_list, area, buf);
        if state.len() == 0 {
            render_nothing_listed(Listed::RecentlyAdded, rows, buf, theme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_span_steps_in_a_circle() {
        for span in Timespan::ALL {
            assert_eq!(stepped(stepped(*span, Step::Forward), Step::Back), *span);
        }
        let (first, last) = (Timespan::ALL[0], Timespan::ALL[Timespan::ALL.len() - 1]);
        assert_eq!(stepped(last, Step::Forward), first);
        assert_eq!(stepped(first, Step::Back), last);
    }
}
