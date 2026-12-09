use delegate::delegate;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Pane, PlaylistRow, sharing_note};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, StatefulWidget};

use super::nav::ListNavigationState;
use super::size::BORDERS;
use super::{count_line, note_line, pane, render_scrollbar};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub(crate) mod video_overlay;

/// How far what a row says besides its name is from the name.
const NOTE_GAP: usize = 2;

pub struct PlaylistWidget;

#[derive(Debug, Default, Clone)]
pub struct PlaylistWidgetState {
    playlist: Playlist,
    /// The videos of `playlist` as core describes them.
    rows: Vec<PlaylistRow>,
    nav_state: ListNavigationState,
    clipboard: Option<Vec<Video>>,
    video_share: bool,
    theme: ThemeWrapper,
}

impl ThemedWidget for PlaylistWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl PlaylistWidgetState {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme: ThemeWrapper::new(theme),
            ..Default::default()
        }
    }

    /// Shows `playlist`, whose videos core describes as `rows`.
    pub fn set_playlist(&mut self, playlist: Playlist, rows: Vec<PlaylistRow>) {
        self.playlist = playlist;
        self.rows = rows;
        self.nav_state.set_list_len(self.playlist.len());
        if !self.playlist.is_empty() && self.nav_state.selected().is_none() {
            self.select(Some(0));
        }
    }

    pub fn jump_to_playing_video(&mut self) {
        if let Some(index) = self.rows.iter().position(|row| row.playing) {
            self.select(Some(index));
        }
    }

    pub fn jump_to_video(&mut self, video: &Video) {
        if let Some(index) = self.playlist.find(video) {
            self.select(Some(index));
        }
    }

    /// Puts the cursor on `first` and the `count` videos from it on into
    /// the selection.
    pub fn select_from(&mut self, first: usize, count: usize) {
        self.select(Some(first));
        self.reset_offset();
        self.nav_state
            .increase_selection_offset_by(count.saturating_sub(1));
    }

    pub fn get_current_video(&self) -> Option<&Video> {
        match self.nav_state.selected() {
            Some(index) => self.playlist.get(index),
            None => None,
        }
    }

    pub fn yank_clipboard(&mut self) -> Option<(usize, usize)> {
        match self.nav_state.selection_range() {
            Some(range) => {
                self.clipboard = Some(
                    self.playlist
                        .get_range(range.lower, range.upper)
                        .cloned()
                        .collect(),
                );
                Some((range.lower, range.upper))
            }
            None => None,
        }
    }

    pub fn get_clipboard(&self) -> Option<Vec<Video>> {
        self.clipboard.clone()
    }

    pub fn set_video_share(&mut self, sharing: bool) {
        self.video_share = sharing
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

/// The start of `name` that is no wider than `width` cells.
fn fit(name: &str, width: usize) -> &str {
    let mut used = 0;
    for (index, char) in name.char_indices() {
        used += textwrap::core::display_width(char.encode_utf8(&mut [0; 4]));
        if used > width {
            return &name[..index];
        }
    }
    name
}

/// A video as a row of `width` cells: the mark of the playing video, its
/// name, and what core notes about it. A name gives way to the note: the
/// name can be shown in full elsewhere, the note is said nowhere else.
fn row(row: &PlaylistRow, selected: bool, width: usize, theme: Theme) -> Line<'static> {
    let style = |tone| match selected {
        true => theme.cursor(),
        false => theme.tone(tone),
    };
    let mark = match row.playing {
        true => format!("{} ", PlaylistRow::PLAYING),
        false => String::new(),
    };
    let mut width = width.saturating_sub(Line::raw(mark.as_str()).width());
    if let Some((note, _)) = row.note() {
        width = width.saturating_sub(NOTE_GAP + note.len());
    }

    let name = format!("{mark}{}", fit(&row.name, width));
    let mut line = Line::from(Span::styled(name, style(row.tone())));
    if let Some((note, tone)) = row.note() {
        line.push_span(Span::styled(" ".repeat(NOTE_GAP), style(row.tone())));
        line.push_span(Span::styled(note, style(tone)));
    }
    line
}

impl StatefulWidget for PlaylistWidget {
    type State = PlaylistWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();

        let mut block = pane(Pane::Playlist.title(), &state.theme)
            .title_bottom(count_line(state.rows.len(), theme));
        // sharing is said only while it goes on
        if let Some((note, tone)) = sharing_note(state.video_share) {
            block = block.title_top(note_line(note, tone, theme).right_aligned());
        }

        // between the borders, behind the column of the cursor
        let width = usize::from(area.width.saturating_sub(BORDERS)).saturating_sub(CURSOR.len());
        let selection = state.nav_state.selection_range();
        let selected = |index: usize| {
            selection
                .as_ref()
                .is_some_and(|range| (range.lower..=range.upper).contains(&index))
        };
        let playlist: Vec<ListItem> = state
            .rows
            .iter()
            .enumerate()
            .map(|(index, video)| ListItem::new(row(video, selected(index), width, theme)))
            .collect();

        let playlist_len = playlist.len();
        let list = List::new(playlist)
            .block(block)
            .highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        StatefulWidget::render(list, area, buf, state.nav_state.inner());

        let scroll_state = state
            .nav_state
            .vertical_scroll_state()
            .content_length(playlist_len);
        render_scrollbar(area, buf, scroll_state, playlist_len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(name: &str, playing: bool, in_library: bool) -> PlaylistRow {
        PlaylistRow {
            name: name.to_string(),
            playing,
            in_library,
        }
    }

    fn text(video: &PlaylistRow, width: usize) -> String {
        row(video, false, width, Theme::default()).to_string()
    }

    #[test]
    fn a_row_is_the_name_of_its_video() {
        assert_eq!(text(&video("ep1.mkv", false, true), 40), "ep1.mkv");
    }

    #[test]
    fn the_playing_video_has_its_mark() {
        assert_eq!(text(&video("ep1.mkv", true, true), 40), "▶ ep1.mkv");
    }

    #[test]
    fn a_video_that_is_not_in_the_library_says_so() {
        let said = text(&video("ep1.mkv", true, false), 40);
        assert_eq!(said, "▶ ep1.mkv  not in your library");
    }

    #[test]
    fn a_long_name_gives_way_to_the_note() {
        let lost = video("a name that is much too long for its row.mkv", false, false);
        let said = text(&lost, 30);
        assert_eq!(said, "a name th  not in your library");
        assert_eq!(Line::raw(said).width(), 30);
    }

    #[test]
    fn a_name_is_cut_by_what_it_takes_on_the_screen() {
        // a wide character takes two cells, an accented one a single one
        assert_eq!(fit("映画の夜.mkv", 5), "映画");
        assert_eq!(fit("Señorita", 4), "Seño");
        assert_eq!(fit("short", 40), "short");
        assert_eq!(fit("short", 0), "");
    }
}
