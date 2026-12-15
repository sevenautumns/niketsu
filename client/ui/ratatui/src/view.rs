use std::io::{self, Stdout};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use arboard::Clipboard;
use crossterm::event::{DisableMouseCapture, Event, EventStream, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use futures::StreamExt;
use futures::future::OptionFuture;
use gag::Gag;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::fuzzy::FuzzySearch;
use niketsu_core::playlist::file::{PlaylistBrowser, SavedReader};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{
    ChatLine, FolderSearch, LibraryStatus, PlaylistRow, TextField, UiModel, UiState, UserRow,
};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::prelude::CrosstermBackend;
use ratatui::{Frame, Terminal};
use tokio::task::JoinHandle;
use tracing::warn;

use super::widget::playlist::PlaylistWidget;
use crate::command::widget::CommandInputWidgetState;
use crate::config::{RatatuiConfig, ThemeSaver};
use crate::handler::{OverlayState, State};
use crate::keymap::Context;
use crate::mouse::{Clicked, ReportClicks};
use crate::theme::{Theme, ThemeSelection, ThemeState, ThemeWrapper};
use crate::widget::chat::{ChatWidget, ChatWidgetState};
use crate::widget::chat_input::{ChatInputWidget, ChatInputWidgetState};
use crate::widget::database::{DatabaseWidget, DatabaseWidgetState};
use crate::widget::footer::{FooterWidget, FooterWidgetState};
use crate::widget::full_name::FullNameWidgetState;
use crate::widget::help::HelpWidgetState;
use crate::widget::login::LoginWidgetState;
use crate::widget::media::MediaDirWidgetState;
use crate::widget::options::OptionsWidgetState;
use crate::widget::playlist::PlaylistWidgetState;
use crate::widget::playlist_browser::PlaylistBrowserWidgetState;
use crate::widget::recently::RecentlyWidgetState;
use crate::widget::search::SearchWidgetState;
use crate::widget::settings::{Field, SettingsWidgetState};
use crate::widget::size::FOOTER;
use crate::widget::users::{UsersWidget, UsersWidgetState};

#[cfg(test)]
mod tests;

pub struct RatatuiView {
    pub app: App,
    pub model: UiModel,
    /// What core showed when the view last looked: what is on the screen.
    pub shown: UiState,
    pub running: bool,
    /// The row clicked last, until it is too long ago for a second click.
    pub(crate) clicked: Option<Clicked>,
}

/// How far into the screen the user is.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Between the panes.
    #[default]
    Normal,
    /// Inside the focused pane.
    Entered,
    /// In an overlay above the panes.
    Overlay,
}

/// Where the panes of the main screen are drawn.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Panes {
    users: Rect,
    chat: Rect,
    chat_input: Rect,
    database: Rect,
    playlist: Rect,
    pub(crate) footer: Rect,
}

impl Panes {
    fn of(area: Rect) -> Self {
        let [main, footer] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(FOOTER)]).areas(area);

        let [left, right] =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .areas(main);

        let [users, chat, chat_input] = Layout::vertical([
            Constraint::Percentage(25),
            Constraint::Min(5),
            Constraint::Length(4),
        ])
        .areas(left);

        let [database, playlist] =
            Layout::vertical([Constraint::Length(3), Constraint::Min(3)]).areas(right);

        Self {
            users,
            chat,
            chat_input,
            database,
            playlist,
            footer,
        }
    }

    /// The pane at `at` that takes the focus.
    pub(crate) fn at(&self, at: Position) -> Option<State> {
        let panes = [
            (self.users, State::Users),
            (self.chat, State::Chat),
            (self.chat_input, State::ChatInput),
            (self.playlist, State::Playlist),
        ];
        let under = panes.into_iter().find(|(area, _)| area.contains(at));
        under.map(|(_, pane)| pane)
    }
}

pub struct App {
    pub theme_config: RatatuiConfig,
    save_theme: ThemeSaver,
    pub chat_widget_state: ChatWidgetState,
    pub database_widget_state: DatabaseWidgetState,
    pub users_widget_state: UsersWidgetState,
    pub playlist_widget_state: PlaylistWidgetState,
    pub command_input_widget_state: CommandInputWidgetState,
    pub chat_input_widget_state: ChatInputWidgetState,
    pub current_overlay_state: Option<OverlayState>,
    pub options_widget_state: OptionsWidgetState,
    pub help_widget_state: HelpWidgetState,
    pub login_widget_state: LoginWidgetState,
    pub media_widget_state: MediaDirWidgetState,
    pub browser_search_widget_state: SearchWidgetState<FileEntry, FileStore>,
    pub playlist_search_widget_state: SearchWidgetState<Video, Playlist>,
    pub playlist_browser_widget_state: PlaylistBrowserWidgetState,
    pub full_name_widget_state: FullNameWidgetState,
    pub recently_widget_state: RecentlyWidgetState,
    pub footer_widget_state: FooterWidgetState,
    pub settings_widget_state: SettingsWidgetState,
    pub current_browser_search: Option<FuzzySearch<FileEntry>>,
    pub current_playlist_search: Option<FuzzySearch<Video>>,
    /// The look for the folders the path typed as a library folder may go
    /// on to.
    pub current_folder_search: Option<FolderSearch>,
    /// Where the saved playlists are read from.
    read_saved: SavedReader,
    /// The read of the saved playlists, while it runs.
    pub saved_read: Option<JoinHandle<PlaylistBrowser>>,
    pub clipboard: Option<Clipboard>,
    state: State,
    /// Whether the pane of `state` is focused or entered.
    pane_state: ThemeState,
    mode: Mode,
    prev_mode: Option<Mode>,
    /// Where the panes were drawn last, and the overlay.
    pub(crate) panes: Panes,
    pub(crate) overlay_area: Rect,
}

impl App {
    fn new(config: Config) -> App {
        Self::with(
            config,
            RatatuiConfig::load_or_default(),
            RatatuiConfig::save,
            Clipboard::new().ok(),
            PlaylistBrowser::read,
        )
    }

    /// An app that takes what it would read from its surroundings as
    /// arguments, so the same arguments always give the same screen.
    fn with(
        config: Config,
        theme_config: RatatuiConfig,
        save_theme: ThemeSaver,
        clipboard: Option<Clipboard>,
        read_saved: SavedReader,
    ) -> App {
        let joins_on_start = config.joins_on_start();

        let mut app = App {
            chat_widget_state: ChatWidgetState::default(),
            database_widget_state: DatabaseWidgetState::new(),
            users_widget_state: UsersWidgetState::default(),
            playlist_widget_state: PlaylistWidgetState::default(),
            command_input_widget_state: CommandInputWidgetState::default(),
            chat_input_widget_state: ChatInputWidgetState::default(),
            current_overlay_state: None,
            options_widget_state: OptionsWidgetState::new(),
            settings_widget_state: SettingsWidgetState::new(&config, &theme_config.theme_selection),
            help_widget_state: HelpWidgetState::new(),
            login_widget_state: LoginWidgetState::new(&config),
            browser_search_widget_state: SearchWidgetState::new(TextField::LibrarySearch),
            media_widget_state: MediaDirWidgetState::new(config.media_dirs),
            playlist_search_widget_state: SearchWidgetState::new(TextField::PlaylistSearch),
            playlist_browser_widget_state: PlaylistBrowserWidgetState::new(),
            full_name_widget_state: FullNameWidgetState::new("".to_string()),
            recently_widget_state: RecentlyWidgetState::default(),
            footer_widget_state: {
                let mut footer_widget_state = FooterWidgetState::default();
                footer_widget_state.set_content(Context::Panes);
                footer_widget_state
            },
            current_browser_search: None,
            current_playlist_search: None,
            current_folder_search: None,
            read_saved,
            saved_read: None,
            clipboard,
            theme_config,
            save_theme,
            state: State::Playlist,
            pane_state: ThemeState::Focused,
            mode: Mode::Normal,
            prev_mode: None,
            panes: Panes::default(),
            overlay_area: Rect::default(),
        };
        // a room is asked for on start, unless niketsu joins one itself
        if !joins_on_start {
            app.open(OverlayState::Login);
        }
        app
    }

    /// Reads the saved playlists again, away from the front end: a
    /// playlist saved in this run is among them once the read answers.
    pub fn read_saved(&mut self) {
        self.saved_read = Some(tokio::task::spawn((self.read_saved)()));
    }

    pub fn set_current_overlay_state(&mut self, state: Option<OverlayState>) {
        self.current_overlay_state = state;
        self.set_footer();
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.prev_mode = Some(self.mode);
        self.mode = mode;
        self.set_footer();
    }

    /// Opens `overlay` above the panes, or in place of the open one.
    pub fn open(&mut self, overlay: OverlayState) {
        if self.mode != Mode::Overlay {
            self.set_mode(Mode::Overlay);
        }
        self.set_current_overlay_state(Some(overlay));
    }

    pub fn reset_overlay(&mut self) {
        self.current_overlay_state = None;
        if let Some(mode) = self.prev_mode {
            self.mode = mode;
        } else {
            self.mode = Mode::Normal;
        }
        self.set_footer();
    }

    /// Where the user is: what the keymap is asked with.
    pub fn context(&self) -> Context {
        match (self.mode, &self.current_overlay_state) {
            (Mode::Overlay, Some(OverlayState::Settings)) => {
                match self.settings_widget_state.field() {
                    Field::Relay | Field::Port => Context::Settings,
                    Field::JoinOnStart => Context::SettingsJoinOnStart,
                    Field::KeepSharing => Context::SettingsKeepSharing,
                    Field::Theme => Context::SettingsTheme,
                }
            }
            (Mode::Overlay, Some(OverlayState::Help)) if self.help_widget_state.filtering() => {
                Context::HelpFilter
            }
            (Mode::Overlay, Some(OverlayState::MediaDir)) if self.media_widget_state.browsing() => {
                Context::FolderBrowser
            }
            (Mode::Overlay, Some(overlay)) => overlay.context(),
            (Mode::Entered, _) => self.state.context(),
            (Mode::Normal, _) | (Mode::Overlay, None) => Context::Panes,
        }
    }

    /// The theme the screen is drawn in.
    pub fn theme(&self) -> Theme {
        self.theme_config.theme_selection.theme()
    }

    /// The theme of `pane`, and whether it is focused, entered or neither:
    /// only the pane the focus is on is either.
    fn pane(&self, pane: State) -> ThemeWrapper {
        let state = match self.state == pane {
            true => self.pane_state,
            false => ThemeState::Unfocused,
        };
        ThemeWrapper::new(self.theme(), state)
    }

    pub fn current_state(&self) -> State {
        self.state
    }

    pub fn search_browser(&mut self, query: String) {
        self.current_browser_search = self.browser_search_widget_state.fuzzy_search(query);
    }

    pub fn search_playlist(&mut self, query: String) {
        self.current_playlist_search = self.playlist_search_widget_state.fuzzy_search(query);
    }

    pub fn reset_browser_search(&mut self) {
        self.current_browser_search = None;
    }

    pub fn reset_playlist_search(&mut self) {
        self.current_playlist_search = None;
    }

    pub fn get_clipboard(&mut self) -> Result<String> {
        match &mut self.clipboard {
            Some(cb) => cb.get_text().map_err(|e| anyhow::anyhow!("{e:?}")),
            None => bail!("Clipboard not initialized"),
        }
    }

    pub fn set_clipboard(&mut self, text: &str) -> Result<()> {
        match &mut self.clipboard {
            Some(cb) => cb.set_text(text).map_err(|e| anyhow::anyhow!("{e:?}")),
            None => bail!("Clipboard not initialized"),
        }
    }

    /// Brings the footer in line with where the user is.
    pub fn set_footer(&mut self) {
        self.footer_widget_state.set_content(self.context());
    }
}

impl Drop for RatatuiView {
    fn drop(&mut self) {
        self.running = false;
    }
}

impl RatatuiView {
    /// The TUI of the core behind `model`, which runs until the user quits
    /// or core stops.
    pub async fn start(model: UiModel) -> Result<()> {
        let config = Config::clone(&model.state.borrow().config);
        Self::new(App::new(config), model).run().await
    }

    /// A view of `model`. It shows from the start what core shows from the
    /// start: who the user is.
    fn new(app: App, mut model: UiModel) -> Self {
        let shown = model.state.borrow_and_update().clone();
        let mut view = Self {
            app,
            model,
            shown,
            running: true,
            clicked: None,
        };
        view.show_users();
        view.show_chat();
        view
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut terminal = Self::setup_terminal().expect("tui setup failed");
        let mut event = EventStream::new();
        let mut tick_rate = tokio::time::interval(Duration::from_millis(50));
        let _suppress_stderr = Gag::stderr().unwrap();

        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            Self::restore_terminal().ok();
            original_hook(panic);
        }));

        let mut needs_update = false;
        terminal.draw(|f| Self::render(f, &mut self.app))?;
        self.app.read_saved();

        while self.running {
            tokio::select! {
                ct_event = event.next() => {
                    needs_update |= self.handle_event(ct_event);
                },
                Some(search_result) = OptionFuture::from(self.app.current_browser_search.as_mut()) => {
                    self.app.browser_search_widget_state.set_result(search_result);
                    self.app.current_browser_search = None;
                    needs_update = true;
                }
                Some(search_result) = OptionFuture::from(self.app.current_playlist_search.as_mut()) => {
                    self.app.playlist_search_widget_state.set_result(search_result);
                    self.app.current_playlist_search = None;
                    needs_update = true;
                }
                _ = self.app.command_input_widget_state.answered() => {
                    needs_update = true;
                }
                Some(found) = OptionFuture::from(self.app.current_folder_search.as_mut()) => {
                    self.app.media_widget_state.set_fitting(found);
                    self.app.current_folder_search = None;
                    needs_update = true;
                }
                Some(result) = OptionFuture::from(self.app.saved_read.as_mut()) => {
                    match result {
                        Ok(playlist_browser) => {
                            self.app.playlist_browser_widget_state.set_playlist_browser(playlist_browser);
                        },
                        Err(e) => {
                            warn!(?e, "Failed to retrieve playlists");
                        }
                    }
                    self.app.saved_read = None;
                    needs_update = true;
                },
                changed = self.model.state.changed() => match changed {
                    Ok(()) => {
                        self.follow_core();
                        needs_update = true;
                    }
                    // core has stopped
                    Err(_) => self.running = false,
                },
                _ = tick_rate.tick() => {
                    // what the footer said of a line is over
                    if self.app.footer_widget_state.expire(std::time::Instant::now()) {
                        needs_update = true;
                    }
                    if needs_update {
                        terminal.draw(|f| Self::render(f, &mut self.app))?;
                        needs_update = false;
                    }
                }
            }
        }

        Self::restore_terminal()
    }

    fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
        enable_raw_mode().context("failed to enable raw mode")?;
        Self::enter_screen(&mut io::stdout()).context("unable to enter alternate screen")?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))
            .context("failed to create terminal")?;
        terminal.hide_cursor().context("failed to hide cursor")?;
        Ok(terminal)
    }

    fn restore_terminal() -> Result<()> {
        disable_raw_mode().context("failed to disable raw mode")?;
        Self::leave_screen(&mut io::stdout())?;
        Ok(())
    }

    fn enter_screen(out: &mut impl io::Write) -> io::Result<()> {
        execute!(out, EnterAlternateScreen, ReportClicks)
    }

    /// Gives the mouse back as well: a terminal left reporting it selects
    /// no text.
    fn leave_screen(out: &mut impl io::Write) -> io::Result<()> {
        execute!(out, DisableMouseCapture, LeaveAlternateScreen)
    }

    /// Takes what the terminal reports, and says whether the screen may
    /// have changed by it.
    fn handle_event(&mut self, ct_event: Option<Result<Event, std::io::Error>>) -> bool {
        match ct_event {
            Some(Ok(Event::Key(key))) if key.kind == KeyEventKind::Press => self.press(key),
            Some(Ok(Event::Mouse(mouse))) => return self.point(mouse),
            _ => {}
        }
        true
    }

    pub fn transition_enter(&mut self, state: State) {
        self.transition(state);
        self.enter_widget();
    }

    pub(crate) fn enter_widget(&mut self) {
        self.app.set_mode(Mode::Entered);
        self.highlight();
    }

    /// Takes in what core shows now. What a pane shows is worked out by core
    /// from several parts of the state, so it is shown anew when any of them
    /// changed.
    fn follow_core(&mut self) {
        let now = self.model.state.borrow_and_update().clone();
        let before = std::mem::replace(&mut self.shown, now);
        let shown = &self.shown;
        let library = !Arc::ptr_eq(&shown.file_database, &before.file_database);
        let scan = shown.file_database_status != before.file_database_status;
        let playlist = !Arc::ptr_eq(&shown.playlist, &before.playlist);
        let playing = shown.playing_video != before.playing_video;
        let messages = !Arc::ptr_eq(&shown.messages, &before.messages);
        let users = !Arc::ptr_eq(&shown.user_list, &before.user_list);
        let user = shown.user != before.user;
        let room = shown.room_status != before.room_status;
        let sharing = shown.video_share != before.video_share;
        let config = !Arc::ptr_eq(&shown.config, &before.config);

        if library {
            let library = FileStore::clone(&self.shown.file_database);
            self.app
                .browser_search_widget_state
                .set_store(library.clone());
            self.app.recently_widget_state.set_file_database(library);
            let query = self.app.browser_search_widget_state.get_input();
            self.app.search_browser(query);
        }
        if library || scan {
            self.show_library();
        }
        if playlist {
            let playlist = Playlist::clone(&self.shown.playlist);
            self.app.playlist_search_widget_state.set_store(playlist);
        }
        if playlist || playing || library {
            self.show_playlist();
        }
        if messages || user {
            self.show_chat();
        }
        if users || user || room {
            self.show_users();
        }
        if sharing {
            let sharing = self.shown.video_share;
            self.app.playlist_widget_state.set_video_share(sharing);
        }
        // the forms that stay open after a change show what core has made
        // of it; the join form is filled when it opens
        if config {
            let config = &self.shown.config;
            self.app.settings_widget_state.follow(config);
            let folders = config.media_dirs.clone();
            self.app.media_widget_state.set_paths(folders);
        }
    }

    /// Looks for the folders the path typed as a library folder may go on
    /// to. What was offered for what was typed before is gone.
    pub(crate) fn look_for_folders(&mut self) {
        let state = &mut self.app.media_widget_state;
        state.set_fitting(Vec::new());
        let typed = state.get_input();
        self.app.current_folder_search = Some(FolderSearch::new(typed));
    }

    fn show_library(&mut self) {
        let progress = self.shown.file_database_status;
        let videos = self.shown.file_database.len();
        let status = LibraryStatus::new(progress, videos);
        self.app.database_widget_state.set_status(status);
    }

    fn show_playlist(&mut self) {
        let playlist = Playlist::clone(&self.shown.playlist);
        let playing = self.shown.playing_video.as_ref();
        let rows = PlaylistRow::all(&playlist, playing, &self.shown.file_database);
        self.app.playlist_widget_state.set_playlist(playlist, rows);
    }

    fn show_chat(&mut self) {
        let me = &self.shown.user.name;
        let lines = self.shown.messages.iter();
        let lines = lines.map(|message| ChatLine::new(message, me));
        self.app.chat_widget_state.set_lines(lines.collect());
    }

    fn show_users(&mut self) {
        let rows = UserRow::all(&self.shown.user_list, &self.shown.user);
        let room = self.shown.room_status.clone();
        self.app.users_widget_state.set_users(rows, room);
    }

    fn render(f: &mut Frame, app: &mut App) {
        let panes = Panes::of(f.area());
        app.panes = panes;

        let theme = app.theme();
        // the library is never focused
        let library = ThemeWrapper::new(theme, ThemeState::Unfocused);
        f.render_stateful_widget(
            DatabaseWidget { theme: library },
            panes.database,
            &mut app.database_widget_state,
        );

        let playlist = app.pane(State::Playlist);
        f.render_stateful_widget(
            PlaylistWidget { theme: playlist },
            panes.playlist,
            &mut app.playlist_widget_state,
        );

        let users = app.pane(State::Users);
        f.render_stateful_widget(
            UsersWidget { theme: users },
            panes.users,
            &mut app.users_widget_state,
        );

        let chat = app.pane(State::Chat);
        f.render_stateful_widget(
            ChatWidget { theme: chat },
            panes.chat,
            &mut app.chat_widget_state,
        );

        let chat_input = app.pane(State::ChatInput);
        f.render_stateful_widget(
            ChatInputWidget { theme: chat_input },
            panes.chat_input,
            &mut app.chat_input_widget_state,
        );

        match (app.mode, &app.current_overlay_state) {
            (Mode::Overlay, Some(OverlayState::Command)) => {
                OverlayState::Command.render(f, app);
            }
            (Mode::Overlay, Some(overlay)) => {
                f.render_stateful_widget(
                    FooterWidget { theme },
                    panes.footer,
                    &mut app.footer_widget_state,
                );
                overlay.clone().render(f, app);
            }
            _ => {
                f.render_stateful_widget(
                    FooterWidget { theme },
                    panes.footer,
                    &mut app.footer_widget_state,
                );
            }
        }
    }

    pub fn transition(&mut self, to: State) {
        self.app.state = to;
        self.app.pane_state = ThemeState::Focused;
    }

    pub fn highlight(&mut self) {
        self.app.pane_state = ThemeState::Entered;
    }

    pub fn hover_highlight(&mut self) {
        self.app.pane_state = ThemeState::Focused;
    }

    /// Changes the theme: the screen takes it and it is written down, in
    /// the TUI's own file. Nothing else of the settings is the TUI's to
    /// save.
    pub fn set_theme(&mut self, theme_selection: ThemeSelection) {
        self.app
            .settings_widget_state
            .set_theme_selection(theme_selection.clone());
        self.app.theme_config = theme_selection.into();
        if let Err(error) = (self.app.save_theme)(&self.app.theme_config) {
            warn!(%error, "the theme could not be saved");
        }
        self.app.set_footer();
    }
}
