use delegate::delegate;
use niketsu_core::playlist::Playlist;
use niketsu_core::playlist::file::{NamedPlaylist, PlaylistBrowser};
use niketsu_core::ui::{Listed, TextField};
use niketsu_core::util::FuzzyResult;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect, Size};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, List, ListItem, Padding, StatefulWidget, Widget};
use tui_textarea::Input;

use super::cut::{self, behind_cursor};
use super::nav::ListNavigationState;
use super::size::Span;
use super::{
    OverlayWidgetState, TextAreaWrapper, cut_off_line, mark_hits, overlay, render_nothing_listed,
    rule,
};
use crate::theme::{CURSOR, Theme, ThemeWrapper, ThemedWidget};

pub struct PlaylistBrowserWidget;

#[derive(Debug)]
pub struct PlaylistBrowserWidgetState {
    playlist_browser: PlaylistBrowser,
    num_files: Option<usize>,
    fuzzy_result: Vec<FuzzyResult<NamedPlaylist>>,
    input_field: TextAreaWrapper,
    nav_state: ListNavigationState,
    theme: ThemeWrapper,
}

impl ThemedWidget for PlaylistBrowserWidgetState {
    fn theme(&mut self) -> &mut ThemeWrapper {
        &mut self.theme
    }
}

impl PlaylistBrowserWidgetState {
    pub fn new(theme: Theme) -> Self {
        let mut widget = Self {
            theme: ThemeWrapper::new(theme),
            input_field: TextAreaWrapper::default(),
            num_files: None,
            fuzzy_result: Default::default(),
            nav_state: Default::default(),
            playlist_browser: Default::default(),
        };
        widget.select(Some(0));
        widget
    }

    /// Shows `playlist_browser`, looked through for what is typed: the
    /// read may answer after the user has typed. The cursor stays on its
    /// playlist where that is still listed.
    pub fn set_playlist_browser(&mut self, playlist_browser: PlaylistBrowser) {
        let under_cursor = self.selected_title();
        self.playlist_browser = playlist_browser;
        self.num_files = Some(
            self.playlist_browser
                .playlist_map()
                .values()
                .map(|p| p.len())
                .sum(),
        );
        self.fuzzy_result = self.playlist_browser.fuzzy_search(&self.get_input());
        self.nav_state
            .set_list_len(self.num_files.unwrap_or_default());
        let kept = under_cursor.and_then(|title| {
            self.fuzzy_result
                .iter()
                .position(|found| found.entry.title() == title)
        });
        self.select(Some(kept.unwrap_or(0)));
    }

    /// The title of the playlist under the cursor, as its row says it.
    pub fn selected_title(&self) -> Option<String> {
        let found = self.fuzzy_result.get(self.selected()?)?;
        Some(found.entry.title())
    }

    pub fn get_input(&self) -> String {
        self.input_field.get_input()
    }

    pub fn get_playlist(&self) -> Option<Playlist> {
        if let Some(pos) = self.selected()
            && let Some(playlist) = self.fuzzy_result.get(pos)
        {
            return Some(playlist.entry.playlist.get_playlist());
        }
        None
    }

    pub fn reset_all(&mut self) {
        self.select(Some(0));
        self.input_field = TextAreaWrapper::default();
        self.fuzzy_result = self.playlist_browser.fuzzy_search("");
    }

    pub fn input(&mut self, event: impl Into<Input>) {
        self.input_field.input(event);
        let query = self.input_field.get_input();
        self.fuzzy_result = self.playlist_browser.fuzzy_search(&query);
        if self.selected().is_none() & !self.fuzzy_result.is_empty() {
            self.select(Some(0));
        }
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

impl OverlayWidgetState for PlaylistBrowserWidgetState {
    fn size(&self, room: Size) -> Size {
        Size::new(Span::WIDE.of(room.width), Span::TALL.of(room.height))
    }
}

impl StatefulWidget for PlaylistBrowserWidget {
    type State = PlaylistBrowserWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let theme = state.theme.inner();
        let field = TextField::SavedPlaylistSearch;
        let outer_block = overlay(field.label(), theme);

        // the saved playlists on the left, the videos of the one under the
        // cursor on the right
        let [left, right] =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .areas(outer_block.inner(area));
        let [input, found] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(left);

        let filtered_files = state.fuzzy_result.len();
        let num_files = state.num_files.unwrap_or_default();
        let rule = rule(format!("{filtered_files}/{num_files}"), theme)
            .title_top(cut_off_line(filtered_files, theme))
            .padding(Padding::left(1));
        let rows = rule.inner(found);
        let playlists: Vec<ListItem> = state
            .fuzzy_result
            .iter()
            .map(|playlist| mark_playlist_hits(playlist, theme.base(), behind_cursor(rows)))
            .collect();
        let playlists = List::new(playlists)
            .block(rule)
            .highlight_style(theme.cursor())
            .highlight_symbol(CURSOR);

        let under_cursor = state
            .selected()
            .and_then(|position| state.fuzzy_result.get(position));
        let beside = Block::default()
            .style(theme.base())
            .borders(Borders::LEFT)
            .padding(Padding::left(1));
        let width = usize::from(beside.inner(right).width);
        let videos: Vec<ListItem> = under_cursor
            .map(|saved| saved.entry.playlist.get_playlist())
            .iter()
            .flat_map(|playlist| playlist.iter())
            .map(|video| Line::styled(video.as_str().to_string(), theme.base()))
            .map(|video| ListItem::new(cut::fit(video, width)))
            .collect();
        let videos = List::new(videos).block(beside);

        outer_block.render(area, buf);
        state.input_field.render(input, buf, theme, field, true);
        state.nav_state.render(playlists, found, buf);
        if filtered_files == 0 {
            render_nothing_listed(Listed::Found, rows, buf, theme);
        }
        Widget::render(videos, right, buf);
    }
}

fn mark_playlist_hits(
    result: &FuzzyResult<NamedPlaylist>,
    style: Style,
    width: usize,
) -> ListItem<'static> {
    ListItem::new(cut::fit(
        mark_hits(&result.entry.title(), &result.hits, style),
        width,
    ))
}
