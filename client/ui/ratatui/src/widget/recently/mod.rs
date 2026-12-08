use std::cmp::Reverse;
use std::time::SystemTime;

use delegate::delegate;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::ui::{Pane, Timespan, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{List, ListItem, StatefulWidget};

use super::nav::ListNavigationState;
use super::{count_line, note_line, pane};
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
    recent_videos: Vec<FileEntry>,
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

    fn filter_file_database(&mut self) -> Vec<FileEntry> {
        let now = SystemTime::now();
        let mut file_entries: Vec<FileEntry> = self
            .file_database
            .into_iter()
            .filter(|f| match f.modified() {
                Some(ts) => match now.duration_since(*ts) {
                    Ok(diff) => diff <= self.timespan.duration(),
                    Err(_) => false,
                },
                None => false,
            })
            .cloned()
            .collect();
        file_entries.sort_by_key(|f| Reverse(*f.modified().unwrap()));
        file_entries
    }

    fn len(&self) -> usize {
        self.recent_videos.len()
    }

    pub fn get_selected(&mut self) -> Option<Vec<FileEntry>> {
        match self.nav_state.selection_range() {
            Some(range) => Some(
                self.recent_videos
                    .iter()
                    .skip(range.lower)
                    .take(range.len().saturating_add(1))
                    .cloned()
                    .collect(),
            ),
            None => None,
        }
    }

    /// The list the cursor moves in.
    pub fn nav(&mut self) -> &mut ListNavigationState {
        &mut self.nav_state
    }

    delegate! {
        to self.nav_state {
            pub fn reset_offset(&mut self);
            pub fn increase_selection_offset(&mut self);
            pub fn selected(&self) -> Option<usize>;
            pub fn select(&mut self, index: Option<usize>);
        }
    }
}

impl StatefulWidget for RecentlyWidget {
    type State = RecentlyWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();

        let selection = state.nav_state.selection_range();
        let style = |index: usize| {
            let selected = selection
                .as_ref()
                .is_some_and(|range| (range.lower..=range.upper).contains(&index));
            match selected {
                true => theme.cursor(),
                false => theme.base(),
            }
        };
        let recently_added: Vec<ListItem> = state
            .recent_videos
            .iter()
            .enumerate()
            .map(|(index, video)| {
                ListItem::new(Line::styled(video.file_name().to_string(), style(index)))
            })
            .collect();

        let timespan = note_line(state.timespan.label(), Tone::Muted, theme);
        let block = pane(Pane::RecentlyAdded.title(), &state.theme)
            .title_top(timespan.right_aligned())
            .title_bottom(count_line(state.len(), theme));

        let video_list = List::new(recently_added)
            .block(block)
            .highlight_symbol(CURSOR)
            .highlight_style(theme.cursor());

        StatefulWidget::render(video_list, area, buf, state.nav_state.inner());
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
