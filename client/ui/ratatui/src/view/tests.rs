//! Every pane and overlay of the TUI, drawn at a fixed size from fixed data
//! and compared with the snapshot kept in `snapshots/`.
//!
//! The screens are reached the way a user reaches them: what core publishes
//! comes in through `UserInterfaceTrait`, input comes in as key events. No
//! test confirms a form, because confirming writes the user's config.
//!
//! A snapshot is the screen as text, then the styles of its cells. Rows and
//! columns of the styles count from the top left of the text, and a cell
//! drawn white on the terminal's background is left out. A pane or an
//! overlay is cut out of the screen, with the footer as its last row.
//!
//! The snapshots show the screens as they are, defects included. When a
//! change alters a screen, look at the difference with `cargo insta review`
//! and commit the accepted snapshot with the change. `cargo insta test
//! --unreferenced delete` removes the snapshots no test asks for any more.

use std::fmt::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use chrono::{Local, TimeZone};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::file::{NamedPlaylist, PlaylistBrowser};
use niketsu_core::playlist::handler::PlaylistHandler;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::UserList;
use niketsu_core::ui::{
    MessageLevel, MessageSource, PlayerMessage, PlayerMessageInner, UserChange, UserInterface,
    UserInterfaceTrait,
};
use niketsu_core::user::UserStatus;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::Color;
use strum::IntoEnumIterator;

use super::{App, Panes, RatatuiView};
use crate::config::RatatuiConfig;
use crate::handler::OverlayState;
use crate::widget::OverlayWidgetState;
use crate::widget::help::HelpWidgetTab;

const SCREEN: Rect = Rect::new(0, 0, 150, 42);

const ME: &str = "alice";
const ROOM: &str = "lounge";

const FIRST: &str = "Harbour Lights - 01.mkv";
const PLAYING: &str = "Harbour Lights - 02.mkv";
const THIRD: &str = "Harbour Lights - 03.mkv";
/// A name with characters of more than one byte.
const ACCENTED: &str = "Señorita Ōkami - 01.mkv";
/// A name wider than a pane.
const LONG: &str = "The Extraordinarily Long Title of a Video That Does Not Fit Into One Row of the Playlist Pane - 01.mkv";
const URL: &str = "https://example.org/watch?v=harbour";
const NOT_IN_LIBRARY: &str = "Lost Reel.mkv";

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The TUI and the core end of its model.
struct Tui {
    view: RatatuiView,
    core: UserInterface,
}

impl Tui {
    /// The TUI of a user in no room: core has published a room of one.
    fn not_in_a_room() -> Self {
        let config = Config {
            username: ME.into(),
            room: ROOM.into(),
            password: "secret".into(),
            media_dirs: vec!["/videos/shows".into(), "/videos/films".into()],
            ..Default::default()
        };
        let core = UserInterface::new(&config);
        let view = RatatuiView {
            app: App::with(config.clone(), RatatuiConfig::default(), None),
            model: core.model().clone(),
            config,
            running: true,
        };
        let mut tui = Self { view, core };
        tui.core
            .user_list(UserList::new(Default::default(), [user(ME, false)]));
        tui.view.handle_notify();
        tui
    }

    /// The TUI of a user in a room with two others, a library, a playlist
    /// with a playing video, and a chat line of every kind.
    async fn in_room() -> Self {
        let mut tui = Self::not_in_a_room();
        let core = &mut tui.core;
        core.user_list(UserList::new(
            ROOM.into(),
            [user(ME, false), user("bob", true), user("carol", false)],
        ));
        core.file_database(library());
        core.file_database_status(1.0);
        core.playlist(playlist());
        core.video_change(Some(Video::from(PLAYING)));
        for (second, source, level, text) in chat() {
            core.player_message(message(second, source, level, text));
        }
        tui.published().await;
        tui.view
            .app
            .playlist_browser_widget_state
            .set_playlist_browser(saved_playlists());
        tui
    }

    /// Takes in what core published, as the event loop does on a notify,
    /// and waits for the searches that started.
    async fn published(&mut self) {
        self.view.handle_notify();
        self.searched().await;
    }

    /// Waits for the running searches and shows their results, as the
    /// event loop does.
    async fn searched(&mut self) {
        let app = &mut self.view.app;
        if let Some(search) = app.current_browser_search.take() {
            app.browser_search_widget_state.set_result(search.await);
        }
        if let Some(search) = app.current_playlist_search.take() {
            app.playlist_search_widget_state.set_result(search.await);
        }
    }

    fn press(&mut self, key: impl Into<KeyEvent>) -> &mut Self {
        self.view.handle_event(Some(Ok(Event::Key(key.into()))));
        self
    }

    fn press_ctrl(&mut self, key: char) -> &mut Self {
        self.press(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL))
    }

    fn type_text(&mut self, text: &str) -> &mut Self {
        for key in text.chars() {
            self.press(KeyCode::Char(key));
        }
        self
    }

    fn draw(&mut self) -> Buffer {
        let backend = TestBackend::new(SCREEN.width, SCREEN.height);
        let mut terminal = Terminal::new(backend).expect("a terminal on a test backend");
        terminal
            .draw(|frame| RatatuiView::render(frame, &mut self.view.app))
            .expect("drawing into a test backend");
        terminal.backend().buffer().clone()
    }

    /// The whole screen.
    fn screen(&mut self) -> String {
        picture(&self.draw(), &[SCREEN])
    }

    /// One pane of the main screen, and the footer.
    fn pane(&mut self, pane: fn(&Panes) -> Rect) -> String {
        let panes = Panes::of(SCREEN);
        picture(&self.draw(), &[pane(&panes), panes.footer])
    }

    /// The open overlay, and the footer where the overlay leaves it visible.
    fn overlay(&mut self) -> String {
        let buffer = self.draw();
        let footer = Panes::of(SCREEN).footer;
        let app = &self.view.app;
        let overlay = app.current_overlay_state.as_ref().expect("an open overlay");
        let area = match overlay {
            OverlayState::Login(_) => app.login_widget_state.area(SCREEN),
            OverlayState::Settings(_) => app.settings_widget_state.area(SCREEN),
            OverlayState::BrowserSearch(_) => app.browser_search_widget_state.area(SCREEN),
            OverlayState::PlaylistSearch(_) => app.playlist_search_widget_state.area(SCREEN),
            OverlayState::Option(_) => app.options_widget_state.area(SCREEN),
            OverlayState::MediaDir(_) => app.media_widget_state.area(SCREEN),
            OverlayState::PlaylistBrowser(_) => app.playlist_browser_widget_state.area(SCREEN),
            OverlayState::VideoName(_) => app.video_name_widget_state.area(SCREEN),
            OverlayState::Help(_) => app.help_widget_state.area(SCREEN),
            // the command line is drawn in place of the footer
            OverlayState::Command(_) => return picture(&buffer, &[footer]),
        };
        if area.intersects(footer) {
            picture(&buffer, &[area])
        } else {
            picture(&buffer, &[area, footer])
        }
    }
}

fn user(name: &str, ready: bool) -> UserStatus {
    UserChange {
        name: name.into(),
        ready,
    }
    .into()
}

/// A chat line written at `second` of a fixed minute.
fn message(second: u32, source: MessageSource, level: MessageLevel, text: &str) -> PlayerMessage {
    let timestamp = Local
        .with_ymd_and_hms(2026, 1, 2, 20, 15, second)
        .single()
        .expect("a time that exists once");
    PlayerMessageInner {
        message: text.to_string(),
        source,
        level,
        timestamp,
    }
    .into()
}

/// The library. The newest four videos are recently added ones.
fn library() -> FileStore {
    let now = SystemTime::now();
    let video = |name: &str, age: Duration| {
        let path = PathBuf::from("/videos/shows").join(name);
        FileEntry::new(name.to_string(), path, Some(now - age))
    };
    FileStore::from_iter([
        video(FIRST, HOUR),
        video(PLAYING, 2 * HOUR),
        video(THIRD, 3 * DAY),
        video(ACCENTED, 10 * DAY),
        video(LONG, 60 * DAY),
        video("Winter Garden.mkv", 90 * DAY),
    ])
}

fn playlist() -> Playlist {
    Playlist::from_iter([FIRST, PLAYING, THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY])
}

fn saved_playlists() -> PlaylistBrowser {
    let saved = |room: &str, name: &str, videos: &[&str]| NamedPlaylist {
        name: name.to_string(),
        room: room.into(),
        playlist: PlaylistHandler::new(Playlist::from_iter(videos.iter().copied()), None),
    };
    PlaylistBrowser::from_iter([
        saved(ROOM, "2026-01-02_201500.yaml", &[FIRST, PLAYING, THIRD]),
        saved(ROOM, "2025-12-24_190000.yaml", &[ACCENTED, NOT_IN_LIBRARY]),
        saved("matinee", "2025-11-30_140000.yaml", &[URL]),
    ])
}

/// A chat line of every kind, by the second it was written at. One is
/// longer than the chat pane is wide.
fn chat() -> [(u32, MessageSource, MessageLevel, &'static str); 7] {
    use MessageLevel::*;
    use MessageSource::*;
    [
        (1, Room, Normal, "alice joined the room"),
        (7, UserMessage("bob".into()), Normal, "ready when you are"),
        (
            12,
            UserMessage(ME.into()),
            Normal,
            "one minute, getting tea",
        ),
        (
            30,
            UserMessage("carol".into()),
            Normal,
            "I have only seen the first one, and that was years ago, so do not expect me to \
             remember who anybody is or why they are on that boat",
        ),
        (41, UserAction("bob".into()), Normal, "bob started playback"),
        (42, Room, Warn, "Username changed to alice_synergy"),
        (55, Internal, Error, "Nobody in the room shares this video."),
    ]
}

/// The cells of `areas` as text, one area below the other, then the styles
/// of those cells.
fn picture(buffer: &Buffer, areas: &[Rect]) -> String {
    let mut text = String::new();
    let mut styles: Vec<(usize, usize, String)> = Vec::new();
    let rows = areas
        .iter()
        .flat_map(|area| area.rows())
        .map(|row| row.intersection(buffer.area));
    for (line, row) in rows.enumerate() {
        let cells = || row.columns().map(|cell| &buffer[(cell.x, cell.y)]);
        let symbols: String = cells().map(Cell::symbol).collect();
        writeln!(text, "{}", symbols.trim_end()).expect("writing to a string");

        let runs = style_runs(cells());
        match styles.last_mut() {
            Some((_, last, same)) if *same == runs => *last = line,
            _ => styles.push((line, line, runs)),
        }
    }

    writeln!(text, "\nstyles, by row and columns").expect("writing to a string");
    for (first, last, runs) in styles.iter().filter(|(_, _, runs)| !runs.is_empty()) {
        let lines = match first == last {
            true => first.to_string(),
            false => format!("{first}-{last}"),
        };
        writeln!(text, "{lines:>5}  {runs}").expect("writing to a string");
    }
    text
}

/// The styles of a row, as the columns each one spans.
fn style_runs<'a>(cells: impl Iterator<Item = &'a Cell>) -> String {
    let mut runs: Vec<(usize, usize, String)> = Vec::new();
    for (column, cell) in cells.enumerate() {
        let style = style(cell);
        match runs.last_mut() {
            Some((_, end, same)) if *same == style => *end = column + 1,
            _ => runs.push((column, column + 1, style)),
        }
    }
    runs.iter()
        .filter(|(_, _, style)| !style.is_empty())
        .map(|(start, end, style)| format!("{start}..{end} {style}"))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// How a cell is styled; nothing for white on the terminal's background.
fn style(cell: &Cell) -> String {
    let mut style = Vec::new();
    if cell.fg != Color::White {
        style.push(format!("fg:{}", cell.fg));
    }
    if cell.bg != Color::Reset {
        style.push(format!("bg:{}", cell.bg));
    }
    if !cell.modifier.is_empty() {
        style.push(format!("{:?}", cell.modifier));
    }
    style.join(" ")
}

/// Compares `picture` with the snapshot `name`.
fn assert_screen(name: &str, picture: String) {
    insta::with_settings!({
        snapshot_path => "snapshots",
        prepend_module_to_snapshot => false,
        omit_expression => true,
    }, {
        insta::assert_snapshot!(name, picture);
    });
}

#[test]
fn screen_not_in_a_room() {
    let mut tui = Tui::not_in_a_room();
    assert_screen("screen_not_in_a_room", tui.screen());
}

#[tokio::test]
async fn screen_in_room() {
    let mut tui = Tui::in_room().await;
    assert_screen("screen_in_room", tui.screen());
}

#[tokio::test]
async fn pane_users() {
    let mut tui = Tui::in_room().await;
    // from the playlist to the chat, up to the users, in, down one
    tui.press(KeyCode::Left)
        .press(KeyCode::Up)
        .press(KeyCode::Enter)
        .press(KeyCode::Down);
    assert_screen("pane_users_entered", tui.pane(|panes| panes.users));

    tui.core.is_host(true);
    tui.published().await;
    assert_screen("pane_users_hosting", tui.pane(|panes| panes.users));
}

#[tokio::test]
async fn pane_chat() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Left)
        .press(KeyCode::Enter)
        .press(KeyCode::Up)
        .press(KeyCode::Up);
    assert_screen("pane_chat_entered", tui.pane(|panes| panes.chat));
}

#[tokio::test]
async fn pane_chat_input() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Left)
        .press(KeyCode::Down)
        .press(KeyCode::Enter)
        .type_text("back in a minute");
    assert_screen(
        "pane_chat_input_entered",
        tui.pane(|panes| panes.chat_input),
    );
}

#[tokio::test]
async fn pane_database() {
    let mut tui = Tui::in_room().await;
    tui.core.file_database_status(0.4);
    tui.published().await;
    assert_screen("pane_database_scanning", tui.pane(|panes| panes.database));
}

#[tokio::test]
async fn pane_recently() {
    let mut tui = Tui::in_room().await;
    // up from the playlist, in, down one, the selection extended by one
    tui.press(KeyCode::Up)
        .press(KeyCode::Enter)
        .press(KeyCode::Down)
        .press(KeyCode::Char('x'));
    assert_screen("pane_recently_entered", tui.pane(|panes| panes.recently));
}

#[tokio::test]
async fn pane_playlist() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter);
    assert_screen("pane_playlist_entered", tui.pane(|panes| panes.playlist));

    // onto the playing video, the selection extended by one
    tui.press(KeyCode::Down).press(KeyCode::Char('x'));
    assert_screen("pane_playlist_selection", tui.pane(|panes| panes.playlist));

    tui.core.video_share(true);
    tui.published().await;
    assert_screen("pane_playlist_sharing", tui.pane(|panes| panes.playlist));
}

#[tokio::test]
async fn overlay_menu() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' '));
    assert_screen("overlay_menu", tui.overlay());
}

#[tokio::test]
async fn overlay_join_room() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('l'));
    assert_screen("overlay_join_room", tui.overlay());
}

#[tokio::test]
async fn overlay_settings() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    assert_screen("overlay_settings", tui.overlay());
}

#[tokio::test]
async fn overlay_library_folders() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    assert_screen("overlay_library_folders", tui.overlay());
}

#[tokio::test]
async fn overlay_search_library() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('/'));
    tui.searched().await;
    assert_screen("overlay_search_library", tui.overlay());

    // a query that matches the accented name, the selection extended by one
    tui.type_text("01").press_ctrl('x');
    tui.searched().await;
    assert_screen("overlay_search_library_query", tui.overlay());
}

#[tokio::test]
async fn overlay_search_playlist() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter).press(KeyCode::Char('/'));
    tui.searched().await;
    tui.type_text("harb");
    tui.searched().await;
    assert_screen("overlay_search_playlist", tui.overlay());
}

#[tokio::test]
async fn overlay_saved_playlists() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('b'));
    assert_screen("overlay_saved_playlists", tui.overlay());
}

#[tokio::test]
async fn overlay_video_name() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter);
    let down = Playlist::find(&playlist(), &Video::from(LONG)).expect("the long name");
    for _ in 0..down {
        tui.press(KeyCode::Down);
    }
    tui.press(KeyCode::Char('f'));
    assert_screen("overlay_video_name", tui.overlay());
}

#[tokio::test]
async fn overlay_command_line() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':')).type_text("w hello");
    assert_screen("overlay_command_line", tui.overlay());
}

#[tokio::test]
async fn overlay_help() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char('?'));
    for (position, tab) in HelpWidgetTab::iter().enumerate() {
        let name = format!("overlay_help_{position:02}_{tab}").to_lowercase();
        assert_screen(&name, tui.overlay());
        tui.press(KeyCode::Right);
    }
}

#[tokio::test]
async fn command_line_writes_a_message_with_its_spaces() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':'))
        .type_text("w hello big world")
        .press(KeyCode::Enter);
    let messages = tui.view.model.messages.get_inner_arc();
    let last = messages.get(messages.len() - 1).expect("a message");
    assert_eq!(last.message, "hello big world");
}

#[tokio::test]
async fn chat_input_is_the_same_after_a_message_is_sent() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Left)
        .press(KeyCode::Down)
        .press(KeyCode::Enter);
    let empty = tui.pane(|panes| panes.chat_input);

    tui.type_text("back in a minute").press(KeyCode::Enter);
    assert_eq!(tui.pane(|panes| panes.chat_input), empty);
}

#[tokio::test]
async fn library_folders_are_the_same_when_opened_again() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    let first = tui.overlay();

    tui.press(KeyCode::Esc)
        .press(KeyCode::Char(' '))
        .press(KeyCode::Char('m'));
    assert_eq!(tui.overlay(), first);
}

/// Whether a scrollbar is drawn on the right border of `pane`.
fn has_scrollbar(buffer: &Buffer, pane: Rect) -> bool {
    pane.rows()
        .any(|row| buffer[(row.right() - 1, row.y)].symbol() == "█")
}

#[tokio::test]
async fn scrollbar_only_where_the_content_overflows() {
    let mut tui = Tui::in_room().await;
    let panes = Panes::of(SCREEN);
    let buffer = tui.draw();
    assert!(!has_scrollbar(&buffer, panes.users));
    assert!(!has_scrollbar(&buffer, panes.chat));
    assert!(!has_scrollbar(&buffer, panes.playlist));

    // more of each than a pane has rows
    let names: Vec<String> = (0..SCREEN.height)
        .map(|n| format!("number {n:02}"))
        .collect();
    let names = || names.iter().map(String::as_str);
    let core = &mut tui.core;
    core.user_list(UserList::new(
        ROOM.into(),
        names().map(|name| user(name, true)),
    ));
    core.playlist(Playlist::from_iter(names()));
    for name in names() {
        core.player_message(message(0, MessageSource::Room, MessageLevel::Normal, name));
    }
    tui.published().await;
    let buffer = tui.draw();
    assert!(has_scrollbar(&buffer, panes.users));
    assert!(has_scrollbar(&buffer, panes.chat));
    assert!(has_scrollbar(&buffer, panes.playlist));
}

#[test]
fn terminal_keeps_its_mouse() {
    let mut asked = Vec::new();
    RatatuiView::enter_screen(&mut asked).expect("writing to a vector");
    RatatuiView::leave_screen(&mut asked).expect("writing to a vector");
    let asked = String::from_utf8(asked).expect("escape sequences in ASCII");
    // the modes a terminal reports the mouse in
    for mode in ["?1000", "?1002", "?1003", "?1006", "?1015"] {
        assert!(!asked.contains(mode), "asked for mode {mode}");
    }
}
