//! Every pane and overlay of the TUI, drawn at a fixed size from fixed data
//! and compared with the snapshot kept in `snapshots/`.
//!
//! The screens are reached the way a user reaches them: what core publishes
//! comes in as a [`UiState`], input comes in as key events. No
//! test writes a file of the user: the config is core's to save, and the
//! theme goes to a saver of the test's own.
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

// a snapshot names the colours of its cells
#![allow(clippy::disallowed_types)]

use std::cell::RefCell;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{Local, TimeZone};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use futures::future::BoxFuture;
use niketsu_core::chunk::SharedFile;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::file::{NamedPlaylist, PlaylistBrowser};
use niketsu_core::playlist::handler::PlaylistHandler;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::UserList;
use niketsu_core::ui::{
    Action, FileDatabaseChange, FileShareChange, FittingFolder, Join, LISTED_AT_MOST, LineError,
    Listed, MessageLevel, MessageSource, PlayerMessage, PlayerMessageInner, PlaylistStep,
    ReadyToggle, RestoreDefaults, RoomChange, RoomStatus, SettingsChange, TextField, Timespan,
    Tone, UiState, UserInterfaceEvent, UserMessage, UserRow, VideoChange, channel, cut_off_note,
    nothing_listed, port_note, sharing_note,
};
use niketsu_core::user::UserStatus;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::{Margin, Position, Rect};
use ratatui::style::{Color, Modifier};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;

use super::{App, Panes, RatatuiView};
use crate::config::RatatuiConfig;
use crate::handler::{OverlayState, State};
use crate::keymap::{Context, Key};
use crate::theme::ThemeSelection;
use crate::widget::OverlayWidgetState;
use crate::widget::nav::Navigate;

const SCREEN: Rect = Rect::new(0, 0, 150, 42);

/// A terminal as small as one is by default.
const SMALL_SCREEN: Rect = Rect::new(0, 0, 80, 24);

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

/// The core end of a front end's channels: the test says what core shows,
/// and reads what it is asked for.
struct Core {
    ui: watch::Sender<UiState>,
    events: UnboundedReceiver<UserInterfaceEvent>,
    asked: Vec<UserInterfaceEvent>,
}

impl Core {
    fn shows(&mut self, change: impl FnOnce(&mut UiState)) {
        self.ui.send_modify(change);
    }

    /// Takes what the front end asks for. As core does, it shows a change of
    /// the playlist at once, and passes over one that changes nothing.
    fn answer(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            if let UserInterfaceEvent::PlaylistChange(change) = event.clone() {
                let mut playlist = Playlist::clone(&self.ui.borrow().playlist);
                change.apply(&mut playlist);
                if playlist == *self.ui.borrow().playlist {
                    continue;
                }
                self.shows(|ui| ui.playlist = Arc::new(playlist));
            }
            self.asked.push(event);
        }
    }
}

/// The TUI and the core behind it.
struct Tui {
    view: RatatuiView,
    core: Core,
}

impl Tui {
    /// The TUI of a user in no room, who has left the join form it starts
    /// with.
    fn not_in_a_room() -> Self {
        let mut tui = Self::started(config());
        assert_eq!(tui.context(), Context::JoinRoom);
        tui.press(KeyCode::Esc);
        tui
    }

    /// The TUI as it starts with `config`: core has published a room of
    /// one.
    fn started(config: Config) -> Self {
        let (model, ui, events) = channel(&config);
        let core = Core {
            ui,
            events,
            asked: Vec::new(),
        };
        SAVED_THEMES.with_borrow_mut(Vec::clear);
        SAVED_PLAYLISTS.set(saved_playlists());
        let app = App::with(
            config,
            RatatuiConfig::default(),
            save_theme,
            None,
            read_saved,
        );
        let view = RatatuiView::new(app, model);
        let mut tui = Self { view, core };
        tui.core.shows(|ui| {
            ui.user_list = Arc::new(UserList::new(Default::default(), [user(ME, false)]))
        });
        tui.view.follow_core();
        tui
    }

    /// The TUI of a user in a room with two others, of whom bob hosts it,
    /// a library, a playlist with a playing video, and a chat line of
    /// every kind.
    async fn in_room() -> Self {
        let mut tui = Self::not_in_a_room();
        let core = &mut tui.core;
        core.shows(|ui| {
            ui.user_list = Arc::new(UserList::new(
                ROOM.into(),
                [user(ME, false), host("bob", true), user("carol", false)],
            ))
        });
        core.shows(|ui| ui.room_status = in_room(false));
        core.shows(|ui| ui.file_database = Arc::new(library()));
        core.shows(|ui| ui.file_database_status = 1.0);
        core.shows(|ui| ui.playlist = Arc::new(playlist()));
        core.shows(|ui| ui.playing_video = Some(Video::from(PLAYING)));
        for (second, source, level, text) in chat() {
            core.shows(|ui| ui.say(message(second, source, level, text)));
        }
        tui.published().await;
        tui.view
            .app
            .playlist_browser_widget_state
            .set_playlist_browser(saved_playlists());
        tui
    }

    /// Takes in what core shows, as the event loop does when that changed,
    /// and waits for the searches that started.
    async fn published(&mut self) {
        self.core.answer();
        self.view.follow_core();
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
        if app.command_input_widget_state.waits() {
            app.command_input_widget_state.answered().await;
        }
        if let Some(search) = app.current_folder_search.take() {
            app.media_widget_state.set_fitting(search.await);
        }
    }

    /// Waits for the read of the saved playlists and shows them, as the
    /// event loop does.
    async fn saved_read(&mut self) {
        let app = &mut self.view.app;
        let read = app
            .saved_read
            .take()
            .expect("a read of the saved playlists");
        let saved = read.await.expect("the saved playlists");
        app.playlist_browser_widget_state
            .set_playlist_browser(saved);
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

    fn mouse(&mut self, kind: MouseEventKind, at: Position) -> bool {
        self.mouse_with(KeyModifiers::NONE, kind, at)
    }

    /// What the mouse does while `modifiers` are held.
    fn mouse_with(&mut self, modifiers: KeyModifiers, kind: MouseEventKind, at: Position) -> bool {
        let (column, row) = (at.x, at.y);
        let event = MouseEvent {
            kind,
            column,
            row,
            modifiers,
        };
        self.view.handle_event(Some(Ok(Event::Mouse(event))))
    }

    /// A click at `at` of the screen as it is drawn now.
    fn click(&mut self, at: Position) -> &mut Self {
        self.draw();
        self.mouse(MouseEventKind::Down(MouseButton::Left), at);
        self
    }

    /// A click on the row of `area` that says `text`.
    fn click_on(&mut self, area: Rect, text: &str) -> &mut Self {
        let at = place(self, area, text);
        self.click(at)
    }

    /// Types `line` into the command line and confirms it.
    fn command(&mut self, line: &str) -> &mut Self {
        self.press(KeyCode::Char(':'))
            .type_text(line)
            .press(KeyCode::Enter)
    }

    /// What the TUI has asked of core since this was last called.
    fn asked(&mut self) -> Vec<UserInterfaceEvent> {
        self.core.answer();
        std::mem::take(&mut self.core.asked)
    }

    /// The playlist as the change makes it that core was last asked for.
    fn asked_playlist(&mut self) -> Vec<String> {
        let asked = self.asked();
        let Some(UserInterfaceEvent::PlaylistChange(_)) = asked.last() else {
            panic!("the last thing asked for is no change of the playlist: {asked:?}");
        };
        let shown = self.core.ui.borrow();
        let playlist = shown.playlist.iter();
        playlist.map(|video| video.as_str().to_string()).collect()
    }

    fn context(&self) -> Context {
        self.view.app.context()
    }

    fn draw(&mut self) -> Buffer {
        self.draw_on(SCREEN)
    }

    /// The TUI as a terminal of the size of `screen` shows it.
    fn draw_on(&mut self, screen: Rect) -> Buffer {
        let backend = TestBackend::new(screen.width, screen.height);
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

    /// The open overlay, and the footer below it.
    fn overlay(&mut self) -> String {
        self.overlay_on(SCREEN)
    }

    /// The open overlay on a terminal of the size of `screen`, and the
    /// footer below it.
    fn overlay_on(&mut self, screen: Rect) -> String {
        let buffer = self.draw_on(screen);
        let footer = Panes::of(screen).footer;
        match self.overlay_area(screen) {
            Some(area) => picture(&buffer, &[area, footer]),
            // the command line is drawn in place of the footer
            None => picture(&buffer, &[footer]),
        }
    }

    /// Where the open overlay lies on `screen`: for the command line,
    /// where what fits is listed, if anything is.
    fn overlay_area(&self, screen: Rect) -> Option<Rect> {
        let app = &self.view.app;
        let overlay = app.current_overlay_state.as_ref().expect("an open overlay");
        let area = match overlay {
            OverlayState::Login => app.login_widget_state.area(screen),
            OverlayState::Settings => app.settings_widget_state.area(screen),
            OverlayState::BrowserSearch => app.browser_search_widget_state.area(screen),
            OverlayState::PlaylistSearch => app.playlist_search_widget_state.area(screen),
            OverlayState::Recently => app.recently_widget_state.area(screen),
            OverlayState::Option => app.options_widget_state.area(screen),
            OverlayState::MediaDir => app.media_widget_state.area(screen),
            OverlayState::PlaylistBrowser => app.playlist_browser_widget_state.area(screen),
            OverlayState::FullName(_) => app.full_name_widget_state.area(screen),
            OverlayState::Help => app.help_widget_state.area(screen),
            // what fits what is typed, above the line
            OverlayState::Command => return app.command_input_widget_state.list_area(screen),
        };
        Some(area)
    }
}

/// The config of the tests' user, who does not join on start.
fn config() -> Config {
    Config {
        username: ME.into(),
        room: ROOM.into(),
        password: "secret".into(),
        media_dirs: vec!["/videos/shows".into(), "/videos/films".into()],
        ..Default::default()
    }
}

thread_local! {
    /// The themes the TUI of this test saved, by name. A test runs on a
    /// thread of its own.
    static SAVED_THEMES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Saves the theme where the test can read it, in place of the user's file.
fn save_theme(config: &RatatuiConfig) -> anyhow::Result<()> {
    SAVED_THEMES.with_borrow_mut(|saved| saved.push(config.theme_selection.to_string()));
    Ok(())
}

fn saved_themes() -> Vec<String> {
    SAVED_THEMES.with_borrow(Vec::clone)
}

thread_local! {
    /// The saved playlists the TUI of this test reads, in place of the
    /// user's data folder.
    static SAVED_PLAYLISTS: RefCell<PlaylistBrowser> = RefCell::default();
}

/// Reads the saved playlists of this test. It is called on the test's
/// thread, and what it answers is read there.
fn read_saved() -> BoxFuture<'static, PlaylistBrowser> {
    let saved = SAVED_PLAYLISTS.with_borrow(Clone::clone);
    Box::pin(async move { saved })
}

/// The room of the tests, hosted by their user or not.
fn in_room(hosting: bool) -> RoomStatus {
    RoomStatus::InRoom {
        name: ROOM.into(),
        hosting,
    }
}

fn user(name: &str, ready: bool) -> UserStatus {
    UserStatus {
        name: name.into(),
        ready,
        ..Default::default()
    }
}

/// A user who hosts the room.
fn host(name: &str, ready: bool) -> UserStatus {
    UserStatus {
        hosts: true,
        ..user(name, ready)
    }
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
fn screen_on_start() {
    let mut tui = Tui::started(config());
    assert_screen("screen_on_start", tui.screen());
}

#[test]
fn a_room_is_asked_for_on_start_unless_it_is_joined_on_start() {
    let mut asks = Tui::started(config());
    assert_eq!(asks.context(), Context::JoinRoom);
    // joined with as the form stands, or left: the panes are next
    asks.press(KeyCode::Enter);
    assert_eq!(asks.context(), Context::Panes);
    let join = Join {
        username: ME.into(),
        room: ROOM.into(),
        password: "secret".to_string(),
    };
    assert_eq!(asks.asked(), [join.into()]);

    let joins = Tui::started(Config {
        auto_connect: true,
        ..config()
    });
    assert_eq!(joins.context(), Context::Panes);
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
    // from the playlist to the chat, up to the users, in: the cursor is
    // on the first of them
    tui.press(KeyCode::Left)
        .press(KeyCode::Up)
        .press(KeyCode::Enter);
    let on_first = tui.pane(|panes| panes.users);
    // down one, which moves it: the host is another user, and is marked
    // on their row
    tui.press(KeyCode::Down);
    let on_second = tui.pane(|panes| panes.users);
    assert_ne!(on_first, on_second, "the first Down moves the cursor");
    assert_screen("pane_users_entered", on_second);

    // it shows while the user is in the pane, however they leave it
    let shows = |tui: &mut Tui| {
        let users = Panes::of(SCREEN).users;
        let under_cursor = (users.x + 1, users.y + 2);
        let cell = tui.draw().cell(under_cursor).cloned().expect("a cell");
        cell.modifier.contains(Modifier::BOLD)
    };
    assert!(shows(&mut tui));
    tui.press(KeyCode::Tab);
    assert!(!shows(&mut tui), "Tab has left the pane");
    tui.press(KeyCode::BackTab);
    assert!(shows(&mut tui));

    // the room got another host: this user
    tui.core.shows(|ui| ui.room_status = in_room(true));
    tui.core.shows(|ui| {
        ui.user_list = Arc::new(UserList::new(
            ROOM.into(),
            [host(ME, false), user("bob", true), user("carol", false)],
        ))
    });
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
    tui.core.shows(|ui| ui.file_database_status = 0.4);
    tui.published().await;
    assert_screen("pane_database_scanning", tui.pane(|panes| panes.database));
}

#[tokio::test]
async fn pane_playlist() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter);
    assert_screen("pane_playlist_entered", tui.pane(|panes| panes.playlist));

    // onto the playing video, the selection extended by one
    tui.press(KeyCode::Down).press(KeyCode::Char('x'));
    assert_screen("pane_playlist_selection", tui.pane(|panes| panes.playlist));

    tui.core.shows(|ui| ui.video_share = true);
    tui.published().await;
    assert_screen("pane_playlist_sharing", tui.pane(|panes| panes.playlist));

    // onto the video that is not in the library: its mark keeps its tone
    tui.press(KeyCode::End);
    assert_screen(
        "pane_playlist_mark_under_cursor",
        tui.pane(|panes| panes.playlist),
    );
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
async fn overlay_library_folders_lists_what_fits() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text("/videos/s");
    // what is on the disk of the test is not on the screen
    tui.view.app.current_folder_search = None;
    let fitting = |path: &str| FittingFolder {
        path: path.to_string(),
        hits: vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
    };
    tui.view.app.media_widget_state.set_fitting(vec![
        fitting("/videos/series"),
        fitting("/videos/shorts"),
        fitting("/videos/specials"),
    ]);
    tui.press(KeyCode::Tab).press(KeyCode::Tab);
    assert_screen("overlay_library_folders_fitting", tui.overlay());
}

/// A folder of its own for a test, holding the folders `names`.
fn disk(names: &[&str]) -> (tempfile::TempDir, String) {
    let root = tempfile::tempdir().expect("a folder of its own");
    for name in names {
        std::fs::create_dir_all(root.path().join(name)).expect("a folder in it");
    }
    let path = root.path().display().to_string();
    (root, path)
}

#[tokio::test]
async fn tab_fills_in_the_folders_a_typed_path_goes_on_to() {
    let (_root, base) = disk(&["videos", "video archive", "music"]);
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text(&format!("{base}/vid"));
    tui.searched().await;
    let typed = |tui: &Tui| tui.view.app.media_widget_state.get_input();
    let listed = |tui: &Tui| -> Vec<String> {
        let fitting = tui.view.app.media_widget_state.fitting();
        fitting.iter().map(|found| found.path.clone()).collect()
    };
    let archive = format!("{base}/video archive");
    let videos = format!("{base}/videos");
    assert_eq!(listed(&tui), [archive.clone(), videos.clone()]);

    tui.press(KeyCode::Tab);
    assert_eq!(typed(&tui), archive);
    tui.press(KeyCode::Tab);
    assert_eq!(typed(&tui), videos);
    tui.press(KeyCode::BackTab);
    assert_eq!(typed(&tui), archive);
    // the list stays while it is stepped through
    assert_eq!(listed(&tui), [archive.clone(), videos.clone()]);

    // and what is filled in is added as it reads
    tui.press(KeyCode::Tab).press(KeyCode::Enter);
    let added = FileDatabaseChange::ChangePaths(
        ["/videos/shows", "/videos/films", videos.as_str()]
            .iter()
            .map(PathBuf::from)
            .collect(),
    );
    assert_eq!(tui.asked(), [added.into()]);
    assert!(listed(&tui).is_empty());
}

#[tokio::test]
async fn ctrl_b_browses_the_folder_typed() {
    let (_root, base) = disk(&["videos/anime", "music"]);
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text(&base).press_ctrl('b');
    tui.searched().await;
    assert_eq!(tui.context(), Context::FolderBrowser);
    assert_eq!(typed_folder(&tui), format!("{base}/"));
    assert_eq!(
        listed_folders(&tui),
        [format!("{base}/music"), format!("{base}/videos")]
    );
    // as a file manager puts it: on the first of them
    assert_eq!(under_cursor(&tui), Some(format!("{base}/music")));
}

/// The path in the field of the library folders.
fn typed_folder(tui: &Tui) -> String {
    tui.view.app.media_widget_state.get_input()
}

/// The folders listed under the field of the library folders.
fn listed_folders(tui: &Tui) -> Vec<String> {
    let fitting = tui.view.app.media_widget_state.fitting();
    fitting.iter().map(|found| found.path.clone()).collect()
}

/// The folder under the cursor of the list under the field.
fn under_cursor(tui: &Tui) -> Option<String> {
    let state = &tui.view.app.media_widget_state;
    state.under_cursor().map(|found| found.path.clone())
}

/// The library folders asked of core: those of the test's config and
/// `folder`.
fn folders_with(folder: &str) -> UserInterfaceEvent {
    let paths = ["/videos/shows", "/videos/films", folder];
    FileDatabaseChange::ChangePaths(paths.iter().map(PathBuf::from).collect()).into()
}

/// The library folders opened, `path` typed, and browsed from.
async fn browsing(path: &str) -> Tui {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text(path).press_ctrl('b');
    tui.searched().await;
    tui
}

#[tokio::test]
async fn right_goes_into_a_folder_and_left_out_of_it() {
    let (_root, base) = disk(&["videos/anime", "videos/films", "music"]);
    let mut tui = browsing(&base).await;

    // Up and Down move the cursor; the field keeps the folder listed
    tui.press(KeyCode::Down);
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos")));
    tui.press(KeyCode::Up);
    assert_eq!(under_cursor(&tui), Some(format!("{base}/music")));
    tui.press(KeyCode::Down);
    assert_eq!(typed_folder(&tui), format!("{base}/"));

    // into a folder, the cursor on its first
    tui.press(KeyCode::Right);
    tui.searched().await;
    assert_eq!(typed_folder(&tui), format!("{base}/videos/"));
    assert_eq!(
        listed_folders(&tui),
        [
            format!("{base}/videos/anime"),
            format!("{base}/videos/films")
        ]
    );
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos/anime")));

    // a folder with none in it lists no row, and Right goes nowhere
    tui.press(KeyCode::Right);
    tui.searched().await;
    assert_eq!(typed_folder(&tui), format!("{base}/videos/anime/"));
    assert_eq!(listed_folders(&tui), Vec::<String>::new());
    assert_eq!(under_cursor(&tui), None);
    tui.press(KeyCode::Right);
    assert_eq!(typed_folder(&tui), format!("{base}/videos/anime/"));

    // out of the folder listed, the cursor on the one left
    tui.press(KeyCode::Left);
    tui.searched().await;
    assert_eq!(typed_folder(&tui), format!("{base}/videos/"));
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos/anime")));
    tui.press(KeyCode::Down).press(KeyCode::Left);
    tui.searched().await;
    assert_eq!(typed_folder(&tui), format!("{base}/"));
    assert_eq!(
        listed_folders(&tui),
        [format!("{base}/music"), format!("{base}/videos")]
    );
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos")));
    assert_eq!(tui.context(), Context::FolderBrowser);
    assert_eq!(tui.asked(), [], "browsing asks core for nothing");
}

#[tokio::test]
async fn enter_while_browsing_adds_the_folder_under_the_cursor_or_the_one_listed() {
    let (_root, base) = disk(&["videos/anime", "music"]);
    let mut tui = browsing(&base).await;
    tui.press(KeyCode::Down).press(KeyCode::Enter);
    assert_eq!(tui.asked(), [folders_with(&format!("{base}/videos"))]);
    // added, the field is empty and typed into again
    assert_eq!(typed_folder(&tui), "");
    assert_eq!(tui.context(), Context::LibraryFolders);

    // a folder with none in it is the one added
    let mut tui = browsing(&format!("{base}/videos/anime")).await;
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), [folders_with(&format!("{base}/videos/anime"))]);

    // the folder one is in, with Left and Enter
    let mut tui = browsing(&format!("{base}/videos")).await;
    tui.press(KeyCode::Left);
    tui.searched().await;
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), [folders_with(&format!("{base}/videos"))]);
}

#[tokio::test]
async fn esc_or_a_typed_letter_goes_back_to_typing() {
    let (_root, base) = disk(&["videos", "music"]);
    let mut tui = browsing(&base).await;
    tui.press(KeyCode::Down).press(KeyCode::Esc);
    assert_eq!(tui.context(), Context::LibraryFolders);
    assert_eq!(typed_folder(&tui), format!("{base}/"), "the folder listed");
    assert_eq!(under_cursor(&tui), None);
    // which Enter adds
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), [folders_with(&base)]);

    // a letter is typed into the field, which is looked for again
    let mut tui = browsing(&base).await;
    tui.type_text("v");
    assert_eq!(tui.context(), Context::LibraryFolders);
    assert_eq!(typed_folder(&tui), format!("{base}/v"));
    tui.searched().await;
    assert_eq!(listed_folders(&tui), [format!("{base}/videos")]);
}

#[tokio::test]
async fn overlay_library_folders_browsing() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text("/videos/").press_ctrl('b');
    // what is on the disk of the test is not on the screen
    tui.view.app.current_folder_search = None;
    let listed = |path: &str| FittingFolder {
        path: path.to_string(),
        hits: Vec::new(),
    };
    tui.view.app.media_widget_state.set_fitting(vec![
        listed("/videos/films"),
        listed("/videos/series"),
        listed("/videos/shows"),
    ]);
    tui.press(KeyCode::Down);
    assert_screen("overlay_library_folders_browsing", tui.overlay());
}

#[tokio::test]
async fn browse_on_the_command_line_opens_the_library_folders_browsing() {
    let (_root, base) = disk(&["videos"]);
    let mut tui = Tui::in_room().await;
    // a folder in the field, so that the home folder of the user is not
    // what is browsed
    for key in base.chars() {
        tui.view
            .app
            .media_widget_state
            .input(KeyEvent::from(KeyCode::Char(key)));
    }
    tui.command("browse");
    tui.searched().await;
    assert_eq!(tui.context(), Context::FolderBrowser);
    assert_eq!(typed_folder(&tui), format!("{base}/"));
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos")));
}

#[tokio::test]
async fn a_path_nothing_fits_lists_nothing() {
    let (_root, base) = disk(&["videos"]);
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text(&format!("{base}/videos/"));
    tui.searched().await;
    assert!(tui.view.app.media_widget_state.fitting().is_empty());
    tui.press(KeyCode::Tab);
    assert_eq!(
        tui.view.app.media_widget_state.get_input(),
        format!("{base}/videos/")
    );
}

#[tokio::test]
async fn the_command_line_fills_in_a_folder_to_add() {
    let (_root, base) = disk(&["videos", "music"]);
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':'))
        .type_text(&format!("addfolder {base}/mu"));
    tui.searched().await;
    assert!(tui.overlay().contains(&format!("{base}/music")));
    tui.press(KeyCode::Tab);
    assert_eq!(
        tui.view.app.command_input_widget_state.get_input(),
        format!("addfolder {base}/music")
    );

    // of a path nothing fits nothing is listed, and nothing is said to
    // be found: what is typed may be the folder itself
    tui.type_text("/");
    tui.searched().await;
    // the path is the line's alone
    let music = format!("{base}/music");
    assert_eq!(tui.overlay().matches(music.as_str()).count(), 1);
    assert!(!tui.overlay().contains(nothing_listed(Listed::Found).0));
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
async fn a_search_that_found_nothing_says_so() {
    let mut tui = Tui::in_room().await;
    let (nothing, _) = nothing_listed(Listed::Found);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('/'));
    tui.searched().await;
    assert!(!tui.overlay().contains(nothing), "{}", tui.overlay());

    tui.type_text("qqqqqq");
    tui.searched().await;
    let search = tui.overlay();
    assert!(search.contains(nothing), "{search}");
    assert!(search.contains("0/"), "{search}");
}

#[tokio::test]
async fn a_search_shows_what_core_gives_of_what_it_found_and_no_less() {
    let more = LISTED_AT_MOST + 50;
    let file = |video: usize| {
        let name = format!("Long Run - {video:04}.mkv");
        let path = PathBuf::from("/videos/shows").join(&name);
        FileEntry::new(name, path, None)
    };
    let mut tui = Tui::in_room().await;
    tui.core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter((0..more).map(file))));
    tui.published().await;

    // with nothing typed every video is found: the rule counts what is
    // shown, and the videos of the library
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('/'));
    tui.searched().await;
    let search = tui.overlay();
    assert!(
        search.contains(&format!("{LISTED_AT_MOST}/{more}")),
        "{search}"
    );

    // the rule says that there is more, until the search finds fewer
    let (cut_off, _) = cut_off_note(LISTED_AT_MOST).expect("a note");
    assert!(search.contains(&cut_off), "{search}");
    tui.type_text("0007");
    tui.searched().await;
    let search = tui.overlay();
    assert!(search.contains(&format!("1/{more}")), "{search}");
    assert!(!search.contains(&cut_off), "{search}");
}

#[tokio::test]
async fn more_recently_added_videos_than_there_may_be_are_cut_off_with_a_note() {
    let now = SystemTime::now();
    let file = |video: usize| {
        let name = format!("{video:04}.mkv");
        let path = PathBuf::from("/videos/shows").join(&name);
        FileEntry::new(name, path, Some(now - HOUR))
    };
    let mut tui = Tui::in_room().await;
    let at_most = LISTED_AT_MOST;
    tui.core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter((0..=at_most).map(file))));
    tui.published().await;

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('a'));
    let recent = tui.overlay();
    let (cut_off, _) = cut_off_note(at_most).expect("a note");
    assert!(recent.contains(&cut_off), "{recent}");
    assert!(recent.contains(&format!("({at_most})")), "{recent}");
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
async fn overlay_recently() {
    let mut tui = Tui::in_room().await;
    // from the menu, down one, the selection extended by one
    tui.press(KeyCode::Char(' '))
        .press(KeyCode::Char('a'))
        .press(KeyCode::Down)
        .press(KeyCode::Char('x'));
    assert_eq!(tui.context(), Context::Recently);
    assert_screen("overlay_recently", tui.overlay());
}

/// Enter adds the selected videos below the cursor of the playlist, and
/// leaves the recently added videos open, to add more of them.
#[tokio::test]
async fn the_recently_added_videos_are_added_below_the_cursor_and_stay_open() {
    let mut tui = Tui::in_room().await;
    // a playlist of two videos, the cursor on the first
    tui.core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([URL, NOT_IN_LIBRARY])));
    tui.published().await;
    tui.press(KeyCode::Enter);

    // the newest two
    tui.press(KeyCode::Char(' '))
        .press(KeyCode::Char('a'))
        .press(KeyCode::Char('x'))
        .press(KeyCode::Enter);
    assert_eq!(tui.context(), Context::Recently);
    assert_eq!(tui.asked_playlist(), [URL, FIRST, PLAYING, NOT_IN_LIBRARY]);

    tui.press(KeyCode::Esc);
    assert_eq!(tui.context(), Context::Playlist);
}

/// They open anew: the cursor on the first row, nothing else selected,
/// and the time span as it was picked.
#[tokio::test]
async fn the_recently_added_videos_open_anew_on_the_time_span_picked_last() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' '))
        .press(KeyCode::Char('a'))
        .press(KeyCode::Left);
    let picked = tui.overlay();
    assert!(picked.contains(Timespan::Week.label()), "{picked}");

    tui.press(KeyCode::Down)
        .press(KeyCode::Char('x'))
        .press(KeyCode::Esc);
    assert_eq!(tui.context(), Context::Panes);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('a'));
    assert_eq!(tui.overlay(), picked);
}

/// A time span typed on the command line opens the recently added
/// videos on it, as picking one does in the window.
#[tokio::test]
async fn a_time_span_typed_opens_the_recently_added_videos_on_it() {
    let mut tui = Tui::in_room().await;
    tui.command("span past week");
    assert_eq!(tui.context(), Context::Recently);
    let recent = tui.overlay();
    assert!(recent.contains(Timespan::Week.label()), "{recent}");
    assert!(
        recent.contains(THIRD) && !recent.contains(ACCENTED),
        "{recent}"
    );

    tui.press(KeyCode::Esc).command("recent");
    assert_eq!(tui.context(), Context::Recently);
    assert!(tui.overlay().contains(Timespan::Week.label()));
}

#[tokio::test]
async fn overlay_saved_playlists() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('b'));
    assert_screen("overlay_saved_playlists", tui.overlay());
}

/// A playlist saved while niketsu runs is listed when the list opens
/// again: the saved playlists are read anew as it opens.
#[tokio::test]
async fn a_playlist_saved_meanwhile_is_listed_when_the_list_opens_again() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('b'));
    let later = NamedPlaylist {
        name: "2026-02-01_210000.yaml".to_string(),
        room: ROOM.into(),
        playlist: PlaylistHandler::new(Playlist::from_iter([LONG]), None),
    };
    let title = later.title();
    assert!(!tui.overlay().contains(&title));

    SAVED_PLAYLISTS.with_borrow_mut(|saved| {
        let all = saved.playlist_map().values().flatten().cloned();
        *saved = all.chain([later]).collect();
    });
    tui.press(KeyCode::Esc)
        .press(KeyCode::Char(' '))
        .press(KeyCode::Char('b'));
    tui.saved_read().await;
    assert!(tui.overlay().contains(&title));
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
async fn overlay_full_name_over_a_search() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('/'));
    tui.type_text("extraordinarily");
    tui.searched().await;
    tui.press_ctrl('f');
    assert_eq!(tui.context(), Context::FullName);
    // where the search cuts the name
    let screen = picture(&tui.draw_on(SMALL_SCREEN), &[SMALL_SCREEN]);
    assert_screen("overlay_full_name_over_a_search", screen);
}

/// From every list that cuts a name too long for its row, its key shows
/// the whole name under the cursor; Back, and the key again, lead back to
/// the list as it was.
#[tokio::test]
async fn a_name_is_shown_in_full_from_every_list_and_left_for_the_list_as_it_was() {
    let menu = |key: char| vec![KeyCode::Char(' '), KeyCode::Char(key)];
    let down = Playlist::find(&playlist(), &Video::from(LONG)).expect("the long name");
    let mut in_playlist = vec![KeyCode::Enter];
    in_playlist.extend(std::iter::repeat_n(KeyCode::Down, down));
    let search_playlist = vec![KeyCode::Enter, KeyCode::Char('/')];
    let f = KeyEvent::from(KeyCode::Char('f'));
    let ctrl_f = KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL);
    let saved = |tui: &Tui| {
        let state = &tui.view.app.playlist_browser_widget_state;
        state.selected_title().expect("a saved playlist")
    };
    let long = |_: &Tui| LONG.to_string();
    let newest = |_: &Tui| FIRST.to_string();
    let first_folder = |_: &Tui| config().media_dirs[0].clone();
    // where, the keys that lead there, what is typed there, the key, and
    // the name under the cursor
    type Name = fn(&Tui) -> String;
    let lists: [(Context, Vec<KeyCode>, &str, KeyEvent, Name); 6] = [
        (Context::Playlist, in_playlist, "", f, long),
        (
            Context::SearchLibrary,
            menu('/'),
            "extraordinarily",
            ctrl_f,
            long,
        ),
        (
            Context::SearchPlaylist,
            search_playlist,
            "extraordinarily",
            ctrl_f,
            long,
        ),
        (Context::Recently, menu('a'), "", f, newest),
        (Context::SavedPlaylists, menu('b'), "", ctrl_f, saved),
        (Context::LibraryFolders, menu('m'), "", ctrl_f, first_folder),
    ];
    for (list, keys, typed, key, name) in lists {
        for leave in [KeyEvent::from(KeyCode::Esc), key] {
            let mut tui = opened(&keys).await;
            tui.type_text(typed);
            tui.searched().await;
            assert_eq!(tui.context(), list);
            let before = tui.screen();
            let name = name(&tui);

            tui.press(key);
            assert_eq!(tui.context(), Context::FullName, "{list:?}");
            assert!(tui.overlay().contains(&name), "{list:?}: {name}");

            tui.press(leave);
            assert_eq!(tui.context(), list, "{list:?}");
            assert_eq!(tui.screen(), before, "{list:?}");
            assert_eq!(tui.asked(), [], "{list:?}");
        }
    }
}

/// The keys that open each overlay from the panes of a room, by the name
/// of its snapshot. The command line is not among them: it is drawn in
/// place of the footer.
fn overlays() -> Vec<(&'static str, Vec<KeyCode>)> {
    let menu = |key: char| vec![KeyCode::Char(' '), KeyCode::Char(key)];
    let down = Playlist::find(&playlist(), &Video::from(LONG)).expect("the long name");
    let mut video_name = vec![KeyCode::Enter];
    video_name.extend(std::iter::repeat_n(KeyCode::Down, down));
    video_name.push(KeyCode::Char('f'));
    vec![
        ("menu", vec![KeyCode::Char(' ')]),
        ("join_room", menu('l')),
        ("settings", menu('c')),
        ("library_folders", menu('m')),
        ("search_library", menu('/')),
        ("search_playlist", vec![KeyCode::Enter, KeyCode::Char('/')]),
        ("recently", menu('a')),
        ("saved_playlists", menu('b')),
        ("video_name", video_name),
        ("help", vec![KeyCode::Char('?')]),
    ]
}

/// The TUI of a user in a room who has opened the overlay `keys` open.
async fn opened(keys: &[KeyCode]) -> Tui {
    let mut tui = Tui::in_room().await;
    for key in keys {
        tui.press(*key);
    }
    tui.searched().await;
    tui
}

#[tokio::test]
async fn overlays_on_a_small_terminal() {
    for (name, keys) in overlays() {
        let mut tui = opened(&keys).await;
        assert_screen(&format!("small_{name}"), tui.overlay_on(SMALL_SCREEN));
    }
}

#[tokio::test]
async fn a_form_on_a_short_terminal_keeps_its_fields() {
    let menu = |key: char| [KeyCode::Char(' '), KeyCode::Char(key)];
    // the rows between the fields go first, then those above and below
    let mut tui = opened(&menu('c')).await;
    assert_screen("short_settings", tui.overlay_on(Rect::new(0, 0, 80, 12)));
    assert_screen("shorter_settings", tui.overlay_on(Rect::new(0, 0, 80, 8)));

    let mut tui = opened(&menu('l')).await;
    assert_screen("shorter_join_room", tui.overlay_on(Rect::new(0, 0, 80, 6)));
}

#[tokio::test]
async fn an_overlay_stays_on_the_screen_and_off_the_footer() {
    let sizes = [(1, 1), (10, 3), (40, 10), (80, 24), (150, 42), (400, 120)];
    for (name, keys) in overlays() {
        let mut tui = opened(&keys).await;
        for (width, height) in sizes {
            let screen = Rect::new(0, 0, width, height);
            let area = tui.overlay_area(screen).expect("no command line");
            let on = format!("{name} on {width}x{height}: {area}");
            assert_eq!(area.intersection(screen), area, "{on}");
            assert!(area.bottom() <= Panes::of(screen).footer.y, "{on}");
            // and is drawn there, however little there is
            tui.draw_on(screen);
        }
    }
}

#[tokio::test]
async fn an_overlay_is_no_smaller_on_a_larger_terminal() {
    for (name, keys) in overlays() {
        let tui = opened(&keys).await;
        let area = |side: u16| {
            let screen = Rect::new(0, 0, 2 * side, side);
            tui.overlay_area(screen).expect("no command line")
        };
        for side in 1..150 {
            let (smaller, larger) = (area(side), area(side + 1));
            let on = format!("{name}: {smaller} on {side} rows, then {larger}");
            assert!(smaller.width <= larger.width, "{on}");
            // a name takes fewer rows where it has more columns
            if name != "video_name" {
                assert!(smaller.height <= larger.height, "{on}");
            }
        }
    }
}

#[tokio::test]
async fn overlay_command_line() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':')).type_text("say hello");
    assert_screen("overlay_command_line", tui.overlay());
}

#[tokio::test]
async fn overlay_help() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char('?'));
    for (position, tab) in Context::tabs().enumerate() {
        let name = format!("overlay_help_{position:02}_{tab:?}").to_lowercase();
        assert_screen(&name, tui.overlay());
        tui.press(KeyCode::Right);
    }
}

/// `/` in the help types into its filter: the bindings of every tab that
/// fit what is typed, each with its tab. Up and Down are the filter's
/// while it is typed into, and move again once Enter keeps it; `?` then
/// leaves the help; Esc in the filter drops it.
#[tokio::test]
async fn overlay_help_filtered() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char('?'))
        .press(KeyCode::Char('/'))
        .type_text("undo");
    assert_eq!(tui.context(), Context::HelpFilter);
    assert_screen("overlay_help_filtered", tui.overlay());
    let typed = tui.overlay();
    tui.press(KeyCode::Down);
    assert_eq!(tui.overlay(), typed, "the cursor stays while typing");

    // a `?` typed into the filter is text, and leaves nothing
    tui.press(KeyCode::Char('?'));
    assert_eq!(tui.context(), Context::HelpFilter);
    tui.press(KeyCode::Backspace).press(KeyCode::Enter);
    assert_eq!(tui.context(), Context::Help);
    let kept = tui.overlay();
    tui.press(KeyCode::Down);
    assert_ne!(tui.overlay(), kept, "the cursor moves once it is kept");
    tui.press(KeyCode::Char('/')).type_text("qqq");
    assert_screen("overlay_help_filtered_nothing", tui.overlay());

    tui.press(KeyCode::Esc);
    assert_eq!(tui.context(), Context::Help);
    tui.press(KeyCode::Char('?'));
    assert_eq!(tui.context(), Context::Panes);
}

#[tokio::test]
async fn command_line_writes_a_message_with_its_spaces() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':'))
        .type_text("say hello big world")
        .press(KeyCode::Enter);
    let message = UserMessage {
        message: "hello big world".to_string(),
    };
    assert_eq!(tui.asked(), [message.into()]);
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

#[tokio::test]
async fn a_choice_from_the_menu_closes_it() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' '));
    assert_eq!(tui.context(), Context::Menu);

    tui.press(KeyCode::Char('r'));
    assert_eq!(tui.context(), Context::Panes);
    assert_eq!(tui.asked(), [ReadyToggle.into()]);
}

#[tokio::test]
async fn an_overlay_is_left_by_esc_and_by_the_key_that_opened_it_and_by_no_other() {
    // the menu, the help, and a name shown in full: what any key closed
    let opened_by = [
        (Context::Menu, KeyCode::Char(' ')),
        (Context::Help, KeyCode::Char('?')),
        (Context::FullName, KeyCode::Char('f')),
    ];
    for (overlay, key) in opened_by {
        let mut tui = Tui::in_room().await;
        tui.press(KeyCode::Enter).press(KeyCode::Down);

        tui.press(key);
        assert_eq!(tui.context(), overlay);
        // a key it does not bind, and one that is bound where it was opened
        tui.press(KeyCode::Char('z')).press(KeyCode::Char('d'));
        assert_eq!(tui.context(), overlay, "a slip of the finger closes it");

        tui.press(key);
        assert_eq!(tui.context(), Context::Playlist, "{overlay:?}");
        tui.press(key).press(KeyCode::Esc);
        assert_eq!(tui.context(), Context::Playlist, "{overlay:?}");
        assert_eq!(tui.asked(), [], "{overlay:?}");
    }
}

#[tokio::test]
async fn every_overlay_of_the_menu_leads_back_to_where_it_was_opened() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter);
    for key in ['l', 'c', '/', 'a', 'b', 'm', 'h'] {
        tui.press(KeyCode::Char(' ')).press(KeyCode::Char(key));
        assert_ne!(tui.context(), Context::Playlist, "{key} opens nothing");
        assert_ne!(tui.context(), Context::Menu, "{key} leaves the menu open");

        tui.press(KeyCode::Esc);
        assert_eq!(tui.context(), Context::Playlist, "after {key}");
    }
    assert_eq!(tui.asked(), []);
}

#[tokio::test]
async fn tab_reaches_the_message_field_from_between_the_panes_and_from_inside_one() {
    let mut tui = Tui::in_room().await;
    // from the playlist, where the focus starts, to the chat and on
    tui.press(KeyCode::Tab).press(KeyCode::Tab);
    assert_eq!(tui.view.app.current_state(), State::ChatInput);
    assert_eq!(tui.context(), Context::Panes);
    tui.press(KeyCode::BackTab);
    assert_eq!(tui.view.app.current_state(), State::Chat);

    // inside a pane Tab goes into the next: what is typed is a message
    tui.press(KeyCode::Enter).press(KeyCode::Tab);
    assert_eq!(tui.context(), Context::ChatInput);
    tui.type_text("hi").press(KeyCode::Enter);
    let hi = niketsu_core::ui::UserMessage {
        message: "hi".to_string(),
    };
    assert_eq!(tui.asked(), [hi.into()]);
    tui.press(KeyCode::Tab);
    assert_eq!(tui.context(), Context::Users);
}

#[tokio::test]
async fn sharing_starts_and_stops_by_a_key_of_its_own() {
    let mut tui = Tui::in_room().await;
    let toggled = [UserInterfaceEvent::from(FileShareChange {})];

    // not sharing: there is nothing to stop
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('u'));
    assert_eq!(tui.asked(), []);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('f'));
    assert_eq!(tui.asked(), toggled);

    // sharing: it is not asked for a second time
    tui.core.shows(|ui| ui.video_share = true);
    tui.published().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('f'));
    assert_eq!(tui.asked(), []);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('u'));
    assert_eq!(tui.asked(), toggled);
}

#[tokio::test]
async fn an_action_typed_does_what_its_key_does() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('r'));
    let by_key = tui.asked();
    tui.command("ready");
    assert_eq!(by_key, [ReadyToggle.into()]);
    assert_eq!(tui.asked(), by_key);
    assert_eq!(tui.context(), Context::Panes);

    tui.command("search");
    assert_eq!(tui.context(), Context::SearchLibrary);
}

#[tokio::test]
async fn a_typed_action_takes_what_it_is_done_to() {
    let mut tui = Tui::in_room().await;

    tui.command("join matinee");
    tui.command("join matinee secret");
    let room = |password: &str| RoomChange {
        room: "matinee".into(),
        password: password.to_string(),
    };
    assert_eq!(tui.asked(), [room("").into(), room("secret").into()]);

    // a room with a space in its name, and a password with one
    tui.command(r#"join "movie night""#);
    tui.command(r#"join "movie night" "open sesame""#);
    let named = |password: &str| RoomChange {
        room: "movie night".into(),
        password: password.to_string(),
    };
    assert_eq!(tui.asked(), [named("").into(), named("open sesame").into()]);

    // a name with spaces in it
    tui.command(&format!("rm {FIRST}"));
    assert_eq!(
        tui.asked_playlist(),
        [PLAYING, THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
    tui.published().await;

    // a position counts from 1; there is none before the first
    tui.command(&format!("mv {THIRD} 0"));
    assert_eq!(tui.asked(), []);
    tui.command(&format!("mv \"{THIRD}\" 1"));
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, PLAYING, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
    tui.published().await;

    // below the cursor of the playlist, which is on its first video
    tui.command("add Winter Garden.mkv");
    assert_eq!(
        tui.asked_playlist(),
        [
            THIRD,
            "Winter Garden.mkv",
            PLAYING,
            ACCENTED,
            LONG,
            URL,
            NOT_IN_LIBRARY
        ]
    );
}

/// What the footer says of the last line of the command line, and
/// whether it ran.
fn said(tui: &Tui) -> (String, bool) {
    let feedback = tui.view.app.footer_widget_state.feedback();
    let feedback = feedback.expect("the footer says how the line went");
    (feedback.text().to_string(), feedback.tone() == Tone::Good)
}

#[tokio::test]
async fn an_empty_line_does_nothing() {
    let mut tui = Tui::in_room().await;
    tui.command("");
    tui.command("   ");
    assert_eq!(tui.asked(), []);
    assert_eq!(tui.context(), Context::Panes);
}

#[tokio::test]
async fn a_line_that_names_no_action_says_so() {
    let mut tui = Tui::in_room().await;
    tui.command("rescan library now");
    assert_eq!(tui.asked(), [FileDatabaseChange::StartUpdate.into()]);
    assert_eq!(said(&tui), ("rescan library now".to_string(), true));

    tui.command("frobnicate now");
    assert_eq!(tui.asked(), []);
    assert_eq!(tui.context(), Context::Panes);
    let error = LineError::NoAction("frobnicate".to_string()).sentence();
    assert_eq!(said(&tui), (error, false));

    // moving around is not typed
    tui.command("back");
    let error = LineError::NoAction("back".to_string()).sentence();
    assert_eq!(said(&tui), (error, false));
}

#[tokio::test]
async fn a_line_that_names_nothing_its_action_is_done_to_says_so() {
    let mut tui = Tui::in_room().await;
    let lost = || LineError::NoVideo("Lost Episode.mkv".into());
    let errors = [
        ("play Lost Episode.mkv", lost()),
        ("rm Lost Episode.mkv", lost()),
        ("goto Lost Episode.mkv", lost()),
        ("mv Lost Episode.mkv 2", lost()),
        ("add notes.txt", LineError::NotAVideo("notes.txt".into())),
        ("rmfolder /nowhere", LineError::NoFolder("/nowhere".into())),
        ("theme Mauve", LineError::NoTheme("Mauve".into())),
        ("span fortnight", LineError::NoTimespan("fortnight".into())),
        ("port 77x", LineError::NoPort("77x".into())),
        // what is needed and not given, and what does not part
        ("play", LineError::NotGiven("video")),
        (&format!("mv {THIRD}"), LineError::NotGiven("position")),
        (
            &format!("mv \"{THIRD}\" 9"),
            LineError::NoPosition("9".into()),
        ),
        ("say", LineError::NotGiven("message")),
        (r#"join "movie night"#, LineError::OpenQuote),
        ("join movie night secret", LineError::NotParted),
    ];
    for (line, error) in errors {
        tui.command(line);
        assert_eq!(said(&tui), (error.sentence(), false), "{line:?}");
    }
    assert_eq!(tui.asked(), []);
    assert_eq!(saved_themes(), Vec::<String>::new());
}

#[tokio::test]
async fn every_action_that_is_about_something_takes_it_on_the_line() {
    let mut tui = Tui::in_room().await;
    let config = config();

    tui.command(&format!("play {THIRD}"));
    let play = |name: &str| UserInterfaceEvent::from(VideoChange { video: name.into() });
    assert_eq!(tui.asked(), [play(THIRD)]);

    let at = |tui: &Tui| tui.view.app.playlist_widget_state.selected();
    tui.command(&format!("goto {ACCENTED}"));
    assert_eq!(at(&tui), playlist().find(&Video::from(ACCENTED)));

    tui.command("relay relay.example.org");
    tui.command("port 7000");
    assert_eq!(
        tui.asked(),
        [
            settings(&config, |s| s.relay = "relay.example.org".into()),
            settings(&config, |s| s.port = 7000),
        ]
    );

    let folders = |folders: &[&str]| -> UserInterfaceEvent {
        FileDatabaseChange::ChangePaths(folders.iter().map(PathBuf::from).collect()).into()
    };
    tui.command("addfolder /videos/new");
    tui.command("rmfolder /videos/films");
    // one that is there already is not added twice
    tui.command("addfolder /videos/shows/");
    assert_eq!(
        tui.asked(),
        [
            folders(&["/videos/shows", "/videos/films", "/videos/new"]),
            folders(&["/videos/shows"]),
        ]
    );

    tui.command("theme tokyo night");
    assert_eq!(saved_themes(), ["Tokyo Night"]);

    tui.command("span past day");
    assert!(tui.overlay().contains("Past day"));
    tui.press(KeyCode::Esc);

    tui.command("search harbour");
    assert_eq!(tui.context(), Context::SearchLibrary);
    assert_eq!(
        tui.view.app.browser_search_widget_state.get_input(),
        "harbour"
    );
    tui.press(KeyCode::Esc);
    tui.command("find okami");
    assert_eq!(tui.context(), Context::SearchPlaylist);
    assert_eq!(
        tui.view.app.playlist_search_widget_state.get_input(),
        "okami"
    );
}

/// The line of the command line as it is typed.
fn line(tui: &Tui) -> String {
    tui.view.app.command_input_widget_state.get_input()
}

#[tokio::test]
async fn tab_completes_the_line_with_what_fits_and_enter_does_it() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':'))
        .type_text("resc")
        .press(KeyCode::Tab);
    assert_eq!(line(&tui), "rescan");
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), [FileDatabaseChange::StartUpdate.into()]);

    // what an action is done to is completed the same way, and Shift+Tab
    // goes the other way round
    tui.press(KeyCode::Char(':')).type_text("play kami");
    tui.press(KeyCode::Tab);
    assert_eq!(line(&tui), format!("play {ACCENTED}"));
    tui.press(KeyCode::Tab).press(KeyCode::BackTab);
    assert_eq!(line(&tui), format!("play {ACCENTED}"));
    tui.press(KeyCode::Enter);
    let video = Video::from(ACCENTED);
    assert_eq!(tui.asked(), [VideoChange { video }.into()]);
}

#[tokio::test]
async fn a_video_of_the_library_is_offered_once_it_is_searched_for() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':')).type_text("add wint");
    tui.searched().await;
    tui.press(KeyCode::Tab);
    assert_eq!(line(&tui), "add Winter Garden.mkv");
}

#[tokio::test]
async fn earlier_lines_come_back_with_up_and_down() {
    let mut tui = Tui::in_room().await;
    tui.command("ready");
    tui.command("rescan");
    tui.asked();
    tui.press(KeyCode::Char(':')).type_text("sto");
    tui.press(KeyCode::Up).press(KeyCode::Up);
    assert_eq!(line(&tui), "ready");
    tui.press(KeyCode::Down).press(KeyCode::Down);
    assert_eq!(line(&tui), "sto");
    tui.press(KeyCode::Up)
        .press(KeyCode::Up)
        .press(KeyCode::Enter);
    assert!(matches!(
        tui.asked()[..],
        [UserInterfaceEvent::ReadyToggle(_)]
    ));
}

#[tokio::test]
async fn overlay_command_line_lists_what_fits() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(':'));
    assert_screen("overlay_command_line_actions", tui.overlay());
    tui.type_text("re");
    assert_screen("overlay_command_line_re", tui.overlay());
    tui.press(KeyCode::Esc);
    tui.press(KeyCode::Char(':')).type_text("rm ");
    assert_screen("overlay_command_line_videos", tui.overlay());
    tui.press(KeyCode::Tab).press(KeyCode::Tab);
    assert_screen("overlay_command_line_taken", tui.overlay());
    tui.press(KeyCode::Esc);

    // the one action that fits says what it takes and does
    tui.press(KeyCode::Char(':')).type_text("resc");
    assert_screen("overlay_command_line_one", tui.overlay());
    tui.press(KeyCode::Esc);

    // a position, from 1, with the video at it
    tui.press(KeyCode::Char(':'))
        .type_text(&format!("mv \"{THIRD}\" "));
    assert_screen("overlay_command_line_positions", tui.overlay());
    tui.press(KeyCode::Esc);

    // the parameter typed stands out, and nothing is offered for a password
    tui.press(KeyCode::Char(':')).type_text("join matinee ");
    assert_screen("overlay_command_line_join", tui.overlay());
    tui.press(KeyCode::Esc);

    tui.press(KeyCode::Char(':')).type_text("xyzzy");
    assert_screen("overlay_command_line_nothing", tui.overlay());
    tui.press(KeyCode::Esc);

    // on a small terminal it stays above the line
    tui.press(KeyCode::Char(':'));
    assert_screen(
        "small_overlay_command_line_actions",
        tui.overlay_on(SMALL_SCREEN),
    );
}

#[tokio::test]
async fn help_opens_on_the_tab_of_where_it_was_asked_for() {
    let mut tui = Tui::in_room().await;
    // in the playlist, by its key and through the menu
    tui.press(KeyCode::Enter).press(KeyCode::Char('?'));
    let by_key = tui.overlay();
    assert!(by_key.contains(Context::Playlist.title()));

    tui.press(KeyCode::Esc)
        .press(KeyCode::Char(' '))
        .press(KeyCode::Char('h'));
    assert_eq!(tui.overlay(), by_key);

    // and another tab is one key away
    tui.press(KeyCode::Right);
    assert!(tui.overlay().contains(Context::Menu.title()));
    tui.press(KeyCode::Left);
    assert_eq!(tui.overlay(), by_key);
}

#[tokio::test]
async fn help_says_what_the_action_under_the_cursor_does() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter).press(KeyCode::Char('?'));
    assert!(tui.overlay().contains(Action::Play.description()));

    tui.press(KeyCode::Down)
        .press(KeyCode::Down)
        .press(KeyCode::Down);
    assert!(tui.overlay().contains(Action::Remove.description()));

    // the last binding of the playlist is the way back, wherever it scrolls
    tui.press(KeyCode::End);
    assert!(tui.overlay().contains(Action::Back.description()));
}

#[tokio::test]
async fn a_saved_playlist_is_added_below_the_cursor() {
    let mut tui = Tui::in_room().await;
    // a playlist of two videos, the cursor on the first
    tui.core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([URL, NOT_IN_LIBRARY])));
    tui.published().await;
    tui.press(KeyCode::Enter);

    // the saved playlist under the cursor of the overlay
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('b'));
    let saved = tui.view.app.playlist_browser_widget_state.get_playlist();
    let saved = saved.expect("a saved playlist under the cursor");
    let saved = saved.iter().map(|video| video.as_str().to_string());
    tui.press(KeyCode::Enter);

    assert_eq!(tui.context(), Context::Playlist);
    let mut expected = vec![URL.to_string()];
    expected.extend(saved);
    expected.push(NOT_IN_LIBRARY.to_string());
    assert_eq!(tui.asked_playlist(), expected);
    assert!(expected.len() > 2, "the saved playlist added nothing");
}

#[tokio::test]
async fn removed_videos_are_pasted_below_the_cursor_and_selected() {
    let mut tui = Tui::in_room().await;
    // the first two videos, taken off
    tui.press(KeyCode::Enter)
        .press(KeyCode::Char('x'))
        .press(KeyCode::Char('d'));
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
    tui.published().await;

    tui.press(KeyCode::Down).press(KeyCode::Char('p'));
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, ACCENTED, FIRST, PLAYING, LONG, URL, NOT_IN_LIBRARY]
    );

    // the pasted videos are the selection: removing takes both off again
    tui.published().await;
    tui.press(KeyCode::Char('d'));
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
}

#[tokio::test]
async fn a_selection_grown_both_ways_is_removed_whole_and_the_cursor_is_on_what_follows() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter)
        .press(KeyCode::Down)
        .press(KeyCode::Char('x'))
        .press(KeyCode::Char('X'))
        .press(KeyCode::Char('d'));
    assert_eq!(tui.asked_playlist(), [ACCENTED, LONG, URL, NOT_IN_LIBRARY]);
    tui.published().await;
    tui.press(KeyCode::Char('d'));
    assert_eq!(tui.asked_playlist(), [LONG, URL, NOT_IN_LIBRARY]);
}

#[tokio::test]
async fn copied_videos_are_moved_by_a_paste() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter)
        .press(KeyCode::Char('y'))
        .press(KeyCode::End)
        .press(KeyCode::Char('p'));
    // in the playlist once, where it was pasted
    assert_eq!(
        tui.asked_playlist(),
        [PLAYING, THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY, FIRST]
    );
}

#[tokio::test]
async fn a_selection_is_reversed_where_it_is() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter)
        .press(KeyCode::Char('x'))
        .press(KeyCode::Char('x'))
        .press(KeyCode::Char('r'));
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, PLAYING, FIRST, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
}

/// The playlist search of a user whose cursor is on the third video of the
/// playlist, with what "harb" finds: the three episodes and the URL.
async fn playlist_search() -> Tui {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter)
        .press(KeyCode::Down)
        .press(KeyCode::Down)
        .press(KeyCode::Char('/'));
    tui.searched().await;
    tui.type_text("harb");
    tui.searched().await;
    let found = tui.view.app.playlist_search_widget_state.get_selected();
    assert_eq!(found, Some(vec![Video::from(FIRST)]));
    tui
}

#[tokio::test]
async fn what_the_playlist_search_found_is_moved_below_the_cursor() {
    let mut tui = playlist_search().await;
    // the first two it found
    tui.press_ctrl('x').press(KeyCode::Enter);
    assert_eq!(
        tui.asked_playlist(),
        [THIRD, FIRST, PLAYING, ACCENTED, LONG, URL, NOT_IN_LIBRARY]
    );
    assert_eq!(tui.context(), Context::Playlist);
}

#[tokio::test]
async fn what_the_playlist_search_found_is_removed_wherever_it_is() {
    let mut tui = playlist_search().await;
    // the last two it found, which do not lie together in the playlist
    tui.press(KeyCode::Down)
        .press(KeyCode::Down)
        .press_ctrl('x');
    tui.press_ctrl('d');
    assert_eq!(
        tui.asked_playlist(),
        [FIRST, PLAYING, ACCENTED, LONG, NOT_IN_LIBRARY]
    );
    assert_eq!(tui.context(), Context::Playlist);
}

#[tokio::test]
async fn a_video_is_added_at_the_end_of_a_playlist_without_a_cursor() {
    let mut tui = Tui::in_room().await;
    tui.core
        .shows(|ui| ui.playlist = Arc::new(Playlist::default()));
    tui.published().await;
    tui.view.app.playlist_widget_state.select(None);

    tui.command("add Winter Garden.mkv");
    assert_eq!(tui.asked_playlist(), ["Winter Garden.mkv"]);
}

#[tokio::test]
async fn the_users_own_row_is_marked_from_the_start() {
    let mut tui = Tui::not_in_a_room();
    let users = tui.pane(|panes| panes.users);
    assert!(
        users.contains(&format!("{ME} ({})", UserRow::YOU)),
        "{users}"
    );
}

#[tokio::test]
async fn sharing_is_said_only_while_it_goes_on() {
    let mut tui = Tui::in_room().await;
    let (said, _) = sharing_note(true).expect("a note while sharing");
    assert!(!tui.pane(|panes| panes.playlist).contains(said));

    tui.core.shows(|ui| ui.video_share = true);
    tui.published().await;
    assert!(tui.pane(|panes| panes.playlist).contains(said));
}

#[tokio::test]
async fn a_user_who_shares_the_playing_video_is_marked() {
    let mut tui = Tui::in_room().await;
    assert!(!tui.pane(|panes| panes.users).contains(UserRow::SHARES));

    let sharing = UserStatus {
        offers: Some(SharedFile {
            name: PLAYING.into(),
            size: 1,
        }),
        ..user("carol", false)
    };
    tui.core.shows(|ui| {
        ui.user_list = Arc::new(UserList::new(
            ROOM.into(),
            [user(ME, false), host("bob", true), sharing],
        ))
    });
    tui.published().await;
    let users = tui.pane(|panes| panes.users);
    assert!(
        users.contains(&format!("carol ({})", UserRow::SHARES)),
        "{users}"
    );
}

#[tokio::test]
async fn the_time_span_steps_on_and_back() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('a'));
    let before = tui.overlay();

    tui.press(KeyCode::Right);
    assert_ne!(tui.overlay(), before);
    tui.press(KeyCode::Left);
    assert_eq!(tui.overlay(), before);
}

#[tokio::test]
async fn the_footer_follows_the_field_of_the_settings() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    assert_eq!(tui.context(), Context::Settings);
    let footer = format!("{}: {}", Key::Space.name(), Action::SetJoinOnStart.label());
    assert!(!tui.overlay().contains(&footer));

    // past the relay and the port, onto the first switch
    tui.press(KeyCode::Down).press(KeyCode::Down);
    assert_eq!(tui.context(), Context::SettingsJoinOnStart);
    assert!(tui.overlay().contains(&footer));

    // a letter is text in the port, and nothing on a switch
    let on_switch = tui.overlay();
    tui.press(KeyCode::Char('q'));
    assert_eq!(tui.overlay(), on_switch);
    assert!(tui.view.running);
}

#[tokio::test]
async fn quit_ends_the_tui_from_between_the_panes_only() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter).press(KeyCode::Char('q'));
    assert!(tui.view.running);

    tui.press(KeyCode::Esc).press(KeyCode::Char('q'));
    assert!(!tui.view.running);
}

/// The settings core is asked for: those of `config`, changed by `change`.
fn settings(config: &Config, change: impl FnOnce(&mut SettingsChange)) -> UserInterfaceEvent {
    let mut settings = SettingsChange {
        relay: config.relay.clone(),
        port: config.port,
        auto_connect: config.auto_connect,
        auto_share: config.auto_share,
    };
    change(&mut settings);
    settings.into()
}

#[tokio::test]
async fn joining_asks_core_for_the_room_and_the_name() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('l'));
    // the form holds what the config holds; the name gets a letter more
    tui.type_text("x").press(KeyCode::Enter);

    // one thing is asked for, so that core saves once
    let join = Join {
        username: format!("{ME}x").into(),
        room: ROOM.into(),
        password: "secret".to_string(),
    };
    assert_eq!(tui.asked(), [join.into()]);
    assert_eq!(tui.context(), Context::Panes);
}

#[tokio::test]
async fn the_join_form_drops_what_was_not_joined_with() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('l'));
    let opened = tui.overlay();

    // typed into the room, left without joining
    tui.press(KeyCode::Down).type_text("x");
    assert_ne!(tui.overlay(), opened);
    tui.press(KeyCode::Esc)
        .press(KeyCode::Char(' '))
        .press(KeyCode::Char('l'));
    assert_eq!(tui.overlay(), opened);
    assert_eq!(tui.asked(), []);
}

#[tokio::test]
async fn a_switch_of_the_settings_is_saved_when_it_is_turned() {
    let mut tui = Tui::in_room().await;
    let config = Config::clone(&tui.view.shown.config);
    // a port that is no port, then down onto the first switch
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.press(KeyCode::Down).type_text("x").press(KeyCode::Down);
    tui.press(KeyCode::Char(' '));

    // the switch alone: what was typed is not confirmed by it
    let joins = settings(&config, |settings| settings.auto_connect = true);
    assert_eq!(tui.asked(), [joins]);
    assert_eq!(tui.context(), Context::SettingsJoinOnStart);

    // core takes it and says so: the port that was typed stays typed
    let typed = tui.overlay();
    tui.core.shows(|ui| {
        ui.config = Arc::new(Config {
            auto_connect: true,
            ..config.clone()
        })
    });
    tui.published().await;
    assert_eq!(tui.overlay(), typed);

    tui.press(KeyCode::Down).press(KeyCode::Char(' '));
    let shares = settings(&config, |settings| {
        settings.auto_connect = true;
        settings.auto_share = true;
    });
    assert_eq!(tui.asked(), [shares]);
}

#[tokio::test]
async fn the_relay_and_the_port_are_saved_when_confirmed() {
    let mut tui = Tui::in_room().await;
    let config = Config::clone(&tui.view.shown.config);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    let opened = tui.overlay();

    // left with Esc, an edit is gone
    tui.type_text("x").press(KeyCode::Esc);
    assert_eq!(tui.asked(), []);
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    assert_eq!(tui.overlay(), opened);

    // confirmed as they are, the settings are not asked for again
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), []);
    assert_eq!(tui.context(), Context::Panes);

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.type_text("x").press(KeyCode::Enter);
    let relay = settings(&config, |settings| settings.relay.push('x'));
    assert_eq!(tui.asked(), [relay]);
    assert_eq!(tui.context(), Context::Panes);
}

#[tokio::test]
async fn a_port_that_is_no_port_is_not_confirmed() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.press(KeyCode::Down)
        .type_text("x")
        .press(KeyCode::Enter);
    assert_eq!(tui.asked(), []);
    assert_eq!(tui.context(), Context::Settings);

    // core's note says why, until the port is one again
    let (note, _) = port_note("x").expect("a note");
    assert!(tui.overlay().contains(note), "{}", tui.overlay());
    assert_screen("overlay_settings_not_a_port", tui.overlay());
    tui.press(KeyCode::Backspace);
    assert!(!tui.overlay().contains(note), "{}", tui.overlay());
}

#[tokio::test]
async fn the_theme_is_shown_and_saved_when_it_changes() {
    let mut tui = Tui::in_room().await;
    let before = tui.screen();
    // up from the relay, around to the theme
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.press(KeyCode::Up);
    assert_eq!(tui.context(), Context::SettingsTheme);
    assert_eq!(saved_themes(), [""; 0]);

    tui.press(KeyCode::Right).press(KeyCode::Right);
    let saved = saved_themes();
    assert_eq!(saved.len(), 2);
    assert_ne!(saved[0], saved[1]);

    // the screen has the theme without the settings being confirmed
    tui.press(KeyCode::Esc);
    assert_ne!(tui.screen(), before);
    // and core is asked for nothing: the theme is the TUI's own
    assert_eq!(tui.asked(), []);

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.press(KeyCode::Left)
        .press(KeyCode::Left)
        .press(KeyCode::Esc);
    assert_eq!(tui.screen(), before);
    assert_eq!(
        saved_themes().last(),
        Some(&ThemeSelection::default().to_string())
    );
}

#[tokio::test]
async fn restore_defaults_sets_back_the_settings_in_core_and_the_theme_here() {
    let mut tui = Tui::in_room().await;
    let before = tui.screen();
    let config = Config::clone(&tui.view.shown.config);
    // core has a relay and a switch that are not the defaults
    tui.core.shows(|ui| {
        ui.config = Arc::new(Config {
            relay: "relay.example.org".to_string(),
            auto_share: true,
            ..config.clone()
        })
    });
    tui.published().await;

    // another theme, and an edit of the relay that is not confirmed
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    tui.press(KeyCode::Up)
        .press(KeyCode::Right)
        .press(KeyCode::Down);
    tui.type_text("x");
    assert!(tui.overlay().contains("relay.example.orgx"));

    tui.press_ctrl('d');
    assert_eq!(tui.asked(), [RestoreDefaults.into()]);
    assert_eq!(
        saved_themes().last(),
        Some(&ThemeSelection::default().to_string())
    );
    assert_eq!(tui.context(), Context::Settings);

    // core answers with the defaults, and the open form shows them
    tui.core.shows(|ui| ui.config = Arc::new(config.clone()));
    tui.published().await;
    assert!(tui.overlay().contains(&config.relay));
    assert!(!tui.overlay().contains("relay.example.org"));
    tui.press(KeyCode::Esc);
    assert_eq!(tui.screen(), before);
}

#[tokio::test]
async fn library_folders_are_saved_by_core_as_they_change() {
    let mut tui = Tui::in_room().await;
    let folders = |folders: &[&str]| -> UserInterfaceEvent {
        FileDatabaseChange::ChangePaths(folders.iter().map(PathBuf::from).collect()).into()
    };
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    // an empty line adds nothing
    tui.press(KeyCode::Enter);
    assert_eq!(tui.asked(), []);
    // what is added is what was typed, cleaned as core says
    tui.type_text(" /videos/new/ ").press(KeyCode::Enter);
    assert_eq!(
        tui.asked(),
        [folders(&["/videos/shows", "/videos/films", "/videos/new"])]
    );
    assert_eq!(tui.view.app.media_widget_state.get_input(), "");

    // the folder under the cursor, the first one
    tui.press_ctrl('d');
    assert_eq!(tui.asked(), [folders(&["/videos/films", "/videos/new"])]);
    assert_eq!(tui.context(), Context::LibraryFolders);

    // the list is two folders long before core has answered: the cursor
    // goes round it, back to the first
    tui.press(KeyCode::Down).press(KeyCode::Down);
    tui.press_ctrl('d');
    assert_eq!(tui.asked(), [folders(&["/videos/new"])]);
}

#[tokio::test]
async fn the_forms_show_the_config_core_publishes() {
    let mut tui = Tui::in_room().await;
    let config = Config::clone(&tui.view.shown.config);
    tui.core.shows(|ui| {
        ui.config = Arc::new(Config {
            username: "alice_synergy".into(),
            relay: "relay.example.org".to_string(),
            media_dirs: vec!["/videos/archive".to_string()],
            ..config
        })
    });
    tui.published().await;

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('l'));
    assert!(tui.overlay().contains("alice_synergy"));
    tui.press(KeyCode::Esc);

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('c'));
    assert!(tui.overlay().contains("relay.example.org"));
    tui.press(KeyCode::Esc);

    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    assert!(tui.overlay().contains("/videos/archive"));
    assert!(!tui.overlay().contains("/videos/shows"));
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
    core.shows(|ui| {
        ui.user_list = Arc::new(UserList::new(
            ROOM.into(),
            names().map(|name| user(name, true)),
        ))
    });
    core.shows(|ui| ui.playlist = Arc::new(Playlist::from_iter(names())));
    for name in names() {
        core.shows(|ui| ui.say(message(0, MessageSource::Room, MessageLevel::Normal, name)));
    }
    tui.published().await;
    let buffer = tui.draw();
    assert!(has_scrollbar(&buffer, panes.users));
    assert!(has_scrollbar(&buffer, panes.chat));
    assert!(has_scrollbar(&buffer, panes.playlist));
}

#[test]
fn the_terminal_gets_its_mouse_back() {
    let modes = |escapes: fn(&mut Vec<u8>) -> std::io::Result<()>, set: char| {
        let mut written = Vec::new();
        escapes(&mut written).expect("writing to a vector");
        let written = String::from_utf8(written).expect("escape sequences in ASCII");
        // the modes a terminal reports the mouse in
        let modes = ["1000", "1002", "1003", "1006", "1015"];
        let is_set = |mode: &&str| written.contains(&format!("?{mode}{set}"));
        modes.into_iter().filter(is_set).collect::<Vec<_>>()
    };
    let asked = modes(RatatuiView::enter_screen, 'h');
    assert_eq!(asked, ["1000", "1006"], "clicks, and not every move");
    let given_back = modes(RatatuiView::leave_screen, 'l');
    assert!(asked.iter().all(|mode| given_back.contains(mode)));
}

/// Where in `area` it says `text`, as it is drawn now.
fn place(tui: &mut Tui, area: Rect, text: &str) -> Position {
    let buffer = tui.draw();
    let says = |at: &Position| {
        let cells = (at.x..area.right()).map(|x| buffer[(x, at.y)].symbol());
        cells.collect::<String>().starts_with(text)
    };
    let mut cells = area.inner(Margin::new(1, 1)).positions();
    cells
        .find(says)
        .unwrap_or_else(|| panic!("{text} is not on the screen"))
}

#[tokio::test]
async fn a_click_enters_the_pane_and_puts_the_cursor_on_the_row() {
    let mut tui = Tui::in_room().await;
    let panes = Panes::of(SCREEN);
    tui.click_on(panes.chat_input, "").type_text("wait");
    assert_eq!(tui.context(), Context::ChatInput);

    tui.click_on(panes.playlist, THIRD);
    assert_eq!(tui.context(), Context::Playlist);
    assert_eq!(tui.view.app.playlist_widget_state.selected(), Some(2));
    assert_eq!(tui.asked(), [], "one click plays nothing");

    tui.click_on(panes.users, "carol");
    assert_eq!(tui.context(), Context::Users);
    assert_eq!(tui.view.app.users_widget_state.cursor(), Some(2));

    // the second line of a message, and what is below all of them
    tui.click_on(panes.chat, "or why they are on");
    assert_eq!(tui.view.app.chat_widget_state.cursor(), Some(3));
    let below = Position::new(panes.chat.x + 3, panes.chat.bottom() - 2);
    tui.click(below);
    assert_eq!(tui.view.app.chat_widget_state.cursor(), Some(3));

    // what was typed is there still, and the library takes no focus
    tui.click_on(panes.database, "");
    assert_eq!(tui.context(), Context::Chat);
    tui.click_on(panes.chat_input, "wait");
    assert_eq!(tui.view.app.chat_input_widget_state.get_input(), "wait");
}

#[tokio::test]
async fn a_double_click_plays_the_video_under_the_pointer() {
    let mut tui = Tui::in_room().await;
    let pane = Panes::of(SCREEN).playlist;
    // more than the pane shows, scrolled to the end
    let names: Vec<String> = (0..90).map(|n| format!("number {n:02}.mkv")).collect();
    let names = || names.iter().map(String::as_str);
    tui.core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter(names())));
    tui.published().await;
    tui.press(KeyCode::Enter).press(KeyCode::End);
    let at = place(&mut tui, pane, "number 70.mkv");
    tui.click(at).click(at);
    let play = |name: &str| UserInterfaceEvent::from(VideoChange { video: name.into() });
    assert_eq!(tui.asked(), [play("number 70.mkv")]);
    tui.click(at);
    assert_eq!(tui.asked(), [], "a third click is a first one");
    assert_eq!(place(&mut tui, pane, "number 70.mkv"), at, "nothing moved");

    // another member takes a video away between two clicks
    let others = names().filter(|name| *name != "number 10.mkv");
    tui.core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter(others)));
    tui.published().await;
    tui.click(at);
    assert_eq!(tui.asked(), [], "it is another video than the one clicked");
}

#[tokio::test]
async fn a_double_click_on_what_a_search_found_goes_there_as_in_the_window() {
    let mut tui = playlist_search().await;
    tui.click_on(SCREEN, PLAYING).click_on(SCREEN, PLAYING);
    assert_eq!(tui.context(), Context::Playlist);
    let video = tui.view.app.playlist_widget_state.get_current_video();
    assert_eq!(video, Some(&Video::from(PLAYING)));
    assert_eq!(tui.asked(), []);
}

#[tokio::test]
async fn a_click_with_ctrl_held_selects_up_to_the_row_either_way() {
    let mut tui = Tui::in_room().await;
    let pane = Panes::of(SCREEN).playlist;
    let click = MouseEventKind::Down(MouseButton::Left);
    let rows = |tui: &mut Tui| tui.view.app.playlist_widget_state.nav().selection_range();
    tui.click_on(pane, THIRD);
    // twice, as no double click comes of it
    for (reach, selected) in [(ACCENTED, 2..=3), (FIRST, 0..=2), (FIRST, 0..=2)] {
        let at = place(&mut tui, pane, reach);
        tui.mouse_with(KeyModifiers::CONTROL, click, at);
        assert_eq!(rows(&mut tui), Some(selected));
    }
    assert_eq!(tui.asked(), []);
}

#[tokio::test]
async fn a_right_click_opens_the_menu_where_it_is_and_keeps_what_is_selected() {
    let mut tui = Tui::in_room().await;
    let panes = Panes::of(SCREEN);
    let right = MouseEventKind::Down(MouseButton::Right);
    tui.click_on(panes.playlist, FIRST)
        .press(KeyCode::Char('x'));
    for (reach, selected) in [(PLAYING, 0..=1), (THIRD, 2..=2)] {
        let at = place(&mut tui, panes.playlist, reach);
        tui.mouse(right, at);
        assert_eq!(tui.context(), Context::Menu);
        tui.press(KeyCode::Esc);
        assert_eq!(tui.context(), Context::Playlist);
        let playlist = &mut tui.view.app.playlist_widget_state;
        assert_eq!(playlist.nav().selection_range(), Some(selected));
    }

    // on a pane that has no row there
    tui.mouse(right, panes.chat_input.as_position());
    assert_eq!(tui.context(), Context::Menu);
    tui.press(KeyCode::Esc);
    assert_eq!(tui.context(), Context::ChatInput);
}

#[tokio::test]
async fn a_click_beside_an_overlay_leaves_it_and_does_nothing_beneath() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('/'));
    let footer = Panes::of(SCREEN).footer;
    tui.click(footer.as_position()).click(Position::new(40, 20));
    assert_eq!(tui.context(), Context::SearchLibrary);
    tui.click_on(Panes::of(SCREEN).users, "carol");
    assert_eq!(tui.context(), Context::Panes);
}

#[tokio::test]
async fn the_wheel_moves_the_list_under_the_pointer_and_stops_at_its_ends() {
    let mut tui = Tui::in_room().await;
    let panes = Panes::of(SCREEN);
    tui.click_on(panes.chat_input, "").draw();
    let cursor = |tui: &Tui| tui.view.app.playlist_widget_state.selected();
    let on_playlist = panes.playlist.as_position();
    tui.mouse(MouseEventKind::ScrollDown, on_playlist);
    assert_eq!(cursor(&tui), Some(1));
    assert_eq!(tui.context(), Context::ChatInput, "no pane is entered");
    for (turn, end) in [
        (MouseEventKind::ScrollUp, 0),
        (MouseEventKind::ScrollDown, playlist().len() - 1),
    ] {
        for _ in 0..20 {
            tui.mouse(turn, on_playlist);
        }
        assert_eq!(cursor(&tui), Some(end));
    }

    // an overlay hides what is beneath
    tui.click_on(panes.playlist, FIRST)
        .press(KeyCode::Char('?'));
    tui.draw();
    tui.mouse(MouseEventKind::ScrollDown, on_playlist);
    assert_eq!(cursor(&tui), Some(0));
}

#[tokio::test]
async fn the_wheel_scrolls_a_chat_that_is_not_entered_at_once_and_back() {
    let mut tui = Tui::in_room().await;
    let chat = Panes::of(SCREEN).chat;
    let turn = |tui: &mut Tui, turn| {
        tui.mouse(turn, chat.as_position());
        tui.pane(|panes| panes.chat)
    };
    for n in 0..SCREEN.height.into() {
        let line = format!("number {n:02}");
        let line = message(0, MessageSource::Room, MessageLevel::Normal, &line);
        tui.core.shows(|ui| ui.say(line));
        tui.published().await;
    }
    let newest = tui.pane(|panes| panes.chat);
    assert!(newest.contains("number 41"));
    let above = turn(&mut tui, MouseEventKind::ScrollUp);
    assert!(!above.contains("number 41"), "{above}");
    let back = turn(&mut tui, MouseEventKind::ScrollDown);
    assert_eq!(back, newest);
    assert_eq!(turn(&mut tui, MouseEventKind::ScrollDown), newest);
}

#[tokio::test]
async fn a_click_on_an_entry_of_the_menu_or_on_a_field_goes_there() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' '));
    tui.click_on(SCREEN, Action::OpenSettings.label());
    assert_eq!(tui.context(), Context::Settings);
    tui.click_on(SCREEN, Action::ChooseTheme.label());
    assert_eq!(tui.context(), Context::SettingsTheme);
    assert_eq!(saved_themes(), [""; 0], "it is gone to, and stays");
    tui.click_on(SCREEN, Action::SetKeepSharing.label());
    let turned = settings(&config(), |settings| settings.auto_share = true);
    assert_eq!(tui.asked(), [turned], "a switch is turned");
    tui.press(KeyCode::Esc);

    tui.press(KeyCode::Char(' '));
    tui.click_on(SCREEN, Action::JoinRoom.label());
    tui.click_on(SCREEN, TextField::Room.label());
    tui.type_text("2").press(KeyCode::Enter);
    let join = Join {
        username: ME.into(),
        room: format!("{ROOM}2").into(),
        password: "secret".to_string(),
    };
    assert_eq!(tui.asked(), [join.into()]);

    tui.press(KeyCode::Char('?'));
    tui.click_on(SCREEN, TextField::HelpFilter.placeholder());
    assert_eq!(tui.context(), Context::HelpFilter);
}

#[tokio::test]
async fn a_click_on_the_line_of_the_tab_turns_the_help() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char('?'));
    let help = tui.overlay_area(SCREEN).expect("the help");
    tui.click_on(help, "1/16").click_on(help, "2/16");
    tui.click_on(help, Context::Chat.title());
    tui.click_on(help, "2/16");
}

#[tokio::test]
async fn a_folder_that_fits_is_clicked_to_fill_it_in_and_twice_to_go_in_while_browsing() {
    let (_root, base) = disk(&["videos/shows", "music"]);
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Char(' ')).press(KeyCode::Char('m'));
    tui.type_text(&format!("{base}/"));
    tui.searched().await;
    tui.click_on(SCREEN, "/videos").click_on(SCREEN, "/videos");
    assert_eq!(typed_folder(&tui), format!("{base}/videos"));
    assert_eq!(tui.context(), Context::LibraryFolders);

    let mut tui = browsing(&base).await;
    tui.click_on(SCREEN, "/videos").click_on(SCREEN, "/videos");
    tui.searched().await;
    assert_eq!(under_cursor(&tui), Some(format!("{base}/videos/shows")));
    // the field is typed into
    let field = tui.overlay_area(SCREEN).expect("an overlay");
    tui.click(Position::new(field.x + 3, field.y + 1));
    assert_eq!(tui.context(), Context::LibraryFolders);
}

#[tokio::test]
async fn u_undoes_and_shift_u_redoes_a_change_of_the_playlist() {
    let mut tui = Tui::in_room().await;
    tui.press(KeyCode::Enter);
    tui.press(KeyCode::Char('u')).press(KeyCode::Char('U'));
    assert_eq!(
        tui.asked(),
        [PlaylistStep::Undo.into(), PlaylistStep::Redo.into()]
    );

    // typed, from anywhere
    tui.press(KeyCode::Esc);
    tui.command("undo");
    assert_eq!(tui.asked(), [PlaylistStep::Undo.into()]);
    assert_eq!(tui.context(), Context::Panes);
}
