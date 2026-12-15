use delegate::delegate;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Pane, PlaylistRow, not_in_library_note, sharing_note};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, StatefulWidget, Widget};

use super::cut::{self, cells};
use super::nav::{ListNavigationState, Navigate};
use super::size::BORDERS;
use super::{count_line, note_line, pane, render_scrollbar};
use crate::theme::{CURSOR, Theme, ThemeWrapper};

/// How far the mark at the end of a row is from the name, and from the
/// end of a name that is cut.
const MARK_GAP: usize = 1;

pub struct PlaylistWidget {
    pub theme: ThemeWrapper,
}

#[derive(Debug, Default, Clone)]
pub struct PlaylistWidgetState {
    playlist: Playlist,
    /// The videos of `playlist` as core describes them.
    rows: Vec<PlaylistRow>,
    nav_state: ListNavigationState,
    clipboard: Option<Vec<Video>>,
    /// The videos that were pasted and the row the first lands on, until
    /// core shows a playlist with them.
    pasted: Option<(usize, Vec<Video>)>,
    video_share: bool,
}

impl PlaylistWidgetState {
    /// Shows `playlist`, whose videos core describes as `rows`.
    pub fn set_playlist(&mut self, playlist: Playlist, rows: Vec<PlaylistRow>) {
        let changed = playlist != self.playlist;
        self.playlist = playlist;
        self.rows = rows;
        self.nav_state.set_list_len(self.playlist.len());
        if changed && let Some((first, videos)) = self.pasted.take() {
            self.select_videos(first, &videos);
        }
        if !self.playlist.is_empty() && self.nav_state.selected().is_none() {
            self.select(Some(0));
        }
    }

    pub fn jump_to_playing_video(&mut self) {
        if let Some(index) = self.rows.iter().position(|row| row.playing) {
            self.nav_state.jump_to(index);
        }
    }

    pub fn jump_to_video(&mut self, video: &Video) {
        if let Some(index) = self.playlist.find(video) {
            self.nav_state.jump_to(index);
        }
    }

    /// Selects the pasted `videos` as soon as they are in the playlist from
    /// the row `first` on: a selection is of rows that are shown.
    pub fn select_pasted(&mut self, first: usize, videos: Vec<Video>) {
        if !self.select_videos(first, &videos) {
            self.pasted = Some((first, videos));
        }
    }

    /// Selects `videos` if they are in the playlist from the row `first`
    /// on, and says whether they are.
    fn select_videos(&mut self, first: usize, videos: &[Video]) -> bool {
        let there = self.playlist.iter().skip(first).take(videos.len());
        let there = there.eq(videos);
        if there {
            self.nav_state.select_from(first, videos.len());
        }
        there
    }

    pub fn get_current_video(&self) -> Option<&Video> {
        match self.nav_state.selected() {
            Some(index) => self.playlist.get(index),
            None => None,
        }
    }

    /// Copies the selected videos, and gives them with the row of the
    /// first.
    pub fn yank_clipboard(&mut self) -> Option<(usize, Vec<Video>)> {
        let (first, last) = self.nav_state.selection_range()?.into_inner();
        let videos: Vec<Video> = self.playlist.get_range(first, last).cloned().collect();
        self.clipboard = Some(videos.clone());
        Some((first, videos))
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
            pub fn selected(&self) -> Option<usize>;
            pub fn select(&mut self, index: Option<usize>);
        }
    }
}

/// A video as a row of `width` cells: the mark of the playing video, its
/// name, and the mark core gives it, if any, at the right edge. A name
/// gives way to the mark: the name can be shown in full elsewhere. On a
/// selected row the mark keeps its tone, on the cursor's ground.
fn row(row: &PlaylistRow, selected: bool, width: usize, theme: Theme) -> Line<'_> {
    let style = match selected {
        true => theme.cursor(),
        false => theme.tone(row.tone()),
    };
    let playing = match row.playing {
        true => format!("{} ", PlaylistRow::PLAYING),
        false => String::new(),
    };
    let room = width.saturating_sub(cells(&playing));
    let name = Line::from(Span::styled(row.name.as_str(), style));
    // the gap before a mark is the cell a cut name leaves after its end
    let mut line = match row.mark() {
        None => cut::fit(name, room),
        Some((mark, _)) => cut::fit_before(name, room.saturating_sub(MARK_GAP + cells(mark))),
    };
    line.spans.insert(0, Span::styled(playing, style));
    if let Some((mark, tone)) = row.mark() {
        // the marks of all rows stand in one column
        let gap = width.saturating_sub(line.width() + cells(mark));
        line.push_span(Span::styled(" ".repeat(gap), style));
        let mark_style = match selected {
            true => theme.on_cursor(tone),
            false => theme.tone(tone),
        };
        line.push_span(Span::styled(mark, mark_style));
    }
    line
}

impl StatefulWidget for PlaylistWidget {
    type State = PlaylistWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = self.theme.inner();

        let mut block = pane(Pane::Playlist.title(), &self.theme)
            .title_bottom(count_line(state.rows.len(), theme));
        if let Some((note, tone)) = not_in_library_note(&state.rows) {
            block = block.title_bottom(note_line(note, tone, theme).left_aligned());
        }
        // sharing is said only while it goes on
        if let Some((note, tone)) = sharing_note(state.video_share) {
            block = block.title_top(note_line(note, tone, theme).right_aligned());
        }

        // between the borders, behind the column of the cursor
        let width = usize::from(area.width.saturating_sub(BORDERS)).saturating_sub(CURSOR.len());
        let nav = &state.nav_state;
        // the cursor's row is the cursor's ground whole, and its spans keep
        // their styles: the mark is drawn in its tone there
        let item = |index, video| {
            let item = ListItem::new(row(video, nav.selects(index), width, theme));
            match nav.selected() == Some(index) {
                true => item.style(theme.cursor()),
                false => item,
            }
        };
        let playlist: Vec<ListItem> = state
            .rows
            .iter()
            .enumerate()
            .map(|(i, v)| item(i, v))
            .collect();

        let playlist_len = playlist.len();
        let list = List::new(playlist).highlight_symbol(CURSOR);

        let rows = block.inner(area);
        block.render(area, buf);
        state.nav_state.render(list, rows, buf);

        let scroll_state = state
            .nav_state
            .vertical_scroll_state()
            .content_length(playlist_len);
        render_scrollbar(area, buf, scroll_state, playlist_len);
    }
}

#[cfg(test)]
mod tests {
    use niketsu_core::ui::Tone;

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
    fn a_video_that_is_not_in_the_library_has_its_mark_at_the_right_edge() {
        let said = text(&video("ep1.mkv", false, false), 20);
        assert_eq!(said, "ep1.mkv            !");
        let said = text(&video("ep1.mkv", true, false), 20);
        assert_eq!(said, "▶ ep1.mkv          !");
    }

    #[test]
    fn a_long_name_gives_way_to_the_mark_and_never_touches_it() {
        let lost = video("a name that is much too long for its row.mkv", false, false);
        let said = text(&lost, 20);
        assert_eq!(said, "a name that is m … !");
        assert_eq!(cells(&said), 20);
        // a name cut short of its room is padded, so that the marks of
        // all rows stand in one column
        let said = text(&lost, 19);
        assert_eq!(said, "a name that is …  !");
        assert_eq!(cells(&said), 19);
    }

    #[test]
    fn a_cut_name_leaves_a_cell_free_at_the_end_of_its_row() {
        let long = video("a name that is much too long for its row.mkv", false, true);
        assert_eq!(text(&long, 19), "a name that is m …");
        assert_eq!(text(&long, 17), "a name that is …");
        let playing = video("a name that is much too long for its row.mkv", true, true);
        assert_eq!(text(&playing, 21), "▶ a name that is m …");
    }

    #[test]
    fn the_mark_keeps_its_tone_under_the_cursor() {
        let theme = Theme::default();
        let lost = video("ep1.mkv", false, false);
        let line = row(&lost, true, 20, theme);
        let mark = line.spans.last().expect("the mark");
        assert_eq!(mark.content, "!");
        assert_eq!(mark.style, theme.on_cursor(Tone::Warning));
        assert_eq!(mark.style.bg, theme.cursor().bg);
        assert_eq!(line.spans[1].style, theme.cursor());
    }
}
