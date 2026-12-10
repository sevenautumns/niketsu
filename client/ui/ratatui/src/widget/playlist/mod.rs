use std::borrow::Cow;

use delegate::delegate;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Pane, PlaylistRow, not_in_library_note, sharing_note};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, StatefulWidget};

use super::nav::ListNavigationState;
use super::size::BORDERS;
use super::{count_line, note_line, pane, render_scrollbar};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub(crate) mod video_overlay;

/// How far the mark at the end of a row is from the name.
const MARK_GAP: usize = 1;
/// What a name that is cut ends in: a space, so that the dots do not
/// crowd the name, and the dots.
const CUT: &str = " …";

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
        self.nav_state.select_from(first, count);
    }

    pub fn get_current_video(&self) -> Option<&Video> {
        match self.nav_state.selected() {
            Some(index) => self.playlist.get(index),
            None => None,
        }
    }

    pub fn yank_clipboard(&mut self) -> Option<(usize, usize)> {
        let (first, last) = self.nav_state.selection_range()?.into_inner();
        self.clipboard = Some(self.playlist.get_range(first, last).cloned().collect());
        Some((first, last))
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

/// How many cells `text` takes on the screen.
fn cells(text: &str) -> usize {
    textwrap::core::display_width(text)
}

/// The start of `name` that is no wider than `width` cells.
fn head(name: &str, width: usize) -> &str {
    let mut used = 0;
    for (index, char) in name.char_indices() {
        used += cells(char.encode_utf8(&mut [0; 4]));
        if used > width {
            return &name[..index];
        }
    }
    name
}

/// `name` in at most `width` cells: whole where it fits, else the start of
/// it that fits before [`CUT`], without spaces of its own at its end. A
/// width too small for a letter and the ending takes what fits of the name.
fn fit(name: &str, width: usize) -> Cow<'_, str> {
    if cells(name) <= width {
        return Cow::Borrowed(name);
    }
    match head(name, width.saturating_sub(cells(CUT))).trim_end() {
        "" => Cow::Borrowed(head(name, width)),
        start => Cow::Owned(format!("{start}{CUT}")),
    }
}

/// A video as a row of `width` cells: the mark of the playing video, its
/// name, and the mark core gives it, if any, at the right edge. A name
/// gives way to the mark: the name can be shown in full elsewhere.
fn row(row: &PlaylistRow, selected: bool, width: usize, theme: Theme) -> Line<'static> {
    let style = |tone| match selected {
        true => theme.cursor(),
        false => theme.tone(tone),
    };
    let playing = match row.playing {
        true => format!("{} ", PlaylistRow::PLAYING),
        false => String::new(),
    };
    let mut room = width.saturating_sub(cells(&playing));
    if let Some((mark, _)) = row.mark() {
        room = room.saturating_sub(MARK_GAP + cells(mark));
    }

    let name = fit(&row.name, room);
    let mut line = Line::from(Span::styled(format!("{playing}{name}"), style(row.tone())));
    if let Some((mark, tone)) = row.mark() {
        // the marks of all rows stand in one column
        let gap = room.saturating_sub(cells(&name)) + MARK_GAP;
        line.push_span(Span::styled(" ".repeat(gap), style(row.tone())));
        line.push_span(Span::styled(mark, style(tone)));
    }
    line
}

impl StatefulWidget for PlaylistWidget {
    type State = PlaylistWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();

        let mut block = pane(Pane::Playlist.title(), &state.theme)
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
        let playlist: Vec<ListItem> = state
            .rows
            .iter()
            .enumerate()
            .map(|(index, video)| ListItem::new(row(video, nav.selects(index), width, theme)))
            .collect();

        let playlist_len = playlist.len();
        let list = List::new(playlist)
            .block(block)
            .highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        state.nav_state.render(list, area, buf);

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
    fn a_cut_name_ends_in_one_space_and_the_dots() {
        let long = video("a name that is much too long for its row.mkv", false, true);
        let said = text(&long, 16);
        assert_eq!(said, "a name that is …");
        assert_eq!(cells(&said), 16);
        // the space the cut falls behind is not a second one
        assert_eq!(text(&long, 17), "a name that is …");
        assert!(!text(&long, 9).contains("  "));
    }

    #[test]
    fn a_name_is_cut_by_what_it_takes_on_the_screen() {
        // a wide character takes two cells, an accented one a single one
        assert_eq!(fit("映画の夜.mkv", 6), "映画 …");
        assert_eq!(fit("映画の夜.mkv", 5), "映 …");
        assert_eq!(fit("Señorita", 6), "Seño …");
        assert_eq!(fit("short", 40), "short");
        assert_eq!(fit("short", 5), "short");
    }

    #[test]
    fn a_width_too_small_for_a_letter_and_the_dots_takes_the_name_alone() {
        assert_eq!(fit("short", 2), "sh");
        assert_eq!(fit("short", 0), "");
        assert_eq!(fit("映画", 2), "映");
    }
}
