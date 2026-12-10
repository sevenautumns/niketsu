use std::io::{self, Stdout};
use std::pin::Pin;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use arboard::Clipboard;
use crossterm::event::{Event, EventStream, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use futures::future::OptionFuture;
use futures::{Future, StreamExt};
use gag::Gag;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::fuzzy::FuzzySearch;
use niketsu_core::playlist::Video;
use niketsu_core::playlist::file::{PlaylistBrowser, SavedReader};
use niketsu_core::ui::{
    Action, ChatLine, FolderSearch, LibraryStatus, PlaylistRow, TextField, UiModel, UserInterface,
    UserRow,
};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::prelude::CrosstermBackend;
use ratatui::{Frame, Terminal};
use tokio::task::JoinHandle;
use tracing::warn;

use super::widget::playlist::PlaylistWidget;
use crate::command::{self, Fits, Names, Typing};
use crate::config::{RatatuiConfig, ThemeSaver};
use crate::handler::login::Login;
use crate::handler::{OverlayState, RenderHandler, State};
use crate::keymap::Context;
use crate::theme::{ThemeSelection, ThemeState, ThemedWidget};
use crate::widget::chat::{ChatWidget, ChatWidgetState};
use crate::widget::chat_input::{ChatInputWidget, ChatInputWidgetState};
use crate::widget::command::{About, CommandInputWidgetState};
use crate::widget::database::{DatabaseWidget, DatabaseWidgetState};
use crate::widget::footer::{FooterWidget, FooterWidgetState};
use crate::widget::help::HelpWidgetState;
use crate::widget::login::LoginWidgetState;
use crate::widget::media::MediaDirWidgetState;
use crate::widget::options::OptionsWidgetState;
use crate::widget::playlist::PlaylistWidgetState;
use crate::widget::playlist::video_overlay::VideoNameWidgetState;
use crate::widget::playlist_browser::PlaylistBrowserWidgetState;
use crate::widget::recently::{RecentlyWidget, RecentlyWidgetState};
use crate::widget::search::SearchWidgetState;
use crate::widget::settings::{Field, SettingsWidgetState};
use crate::widget::size::FOOTER;
use crate::widget::users::{UsersWidget, UsersWidgetState};

#[cfg(test)]
mod tests;

pub struct RatatuiView {
    pub app: App,
    pub model: UiModel,
    pub running: bool,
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
struct Panes {
    users: Rect,
    chat: Rect,
    chat_input: Rect,
    database: Rect,
    recently: Rect,
    playlist: Rect,
    footer: Rect,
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

        let [database, recently, playlist] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Percentage(25),
            Constraint::Min(3),
        ])
        .areas(right);

        Self {
            users,
            chat,
            chat_input,
            database,
            recently,
            playlist,
            footer,
        }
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
    pub playlist_search_widget_state: SearchWidgetState<Video, niketsu_core::playlist::Playlist>,
    pub playlist_browser_widget_state: PlaylistBrowserWidgetState,
    pub video_name_widget_state: VideoNameWidgetState,
    pub recently_widget_state: RecentlyWidgetState,
    pub footer_widget_state: FooterWidgetState,
    pub settings_widget_state: SettingsWidgetState,
    pub current_browser_search: Option<FuzzySearch<FileEntry>>,
    pub current_playlist_search: Option<FuzzySearch<Video>>,
    /// The search of the library for what the command line offers.
    pub current_completion_search: Option<FuzzySearch<FileEntry>>,
    /// The look for the folders the command line offers.
    pub current_completion_folders: Option<FolderSearch>,
    /// The look for the folders the path typed as a library folder may go
    /// on to.
    pub current_folder_search: Option<FolderSearch>,
    /// Where the saved playlists are read from.
    read_saved: SavedReader,
    /// The read of the saved playlists, while it runs.
    pub saved_read: Option<JoinHandle<PlaylistBrowser>>,
    pub clipboard: Option<Clipboard>,
    state: State,
    mode: Mode,
    prev_mode: Option<Mode>,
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
        let theme = theme_config.theme_selection.theme();
        let joins_on_start = config.joins_on_start();

        let mut app = App {
            chat_widget_state: ChatWidgetState::new(theme),
            database_widget_state: DatabaseWidgetState::new(theme),
            users_widget_state: UsersWidgetState::new(theme),
            playlist_widget_state: {
                let mut playlist_state = PlaylistWidgetState::new(theme);
                playlist_state.set_state(ThemeState::Focused);
                playlist_state
            },
            command_input_widget_state: CommandInputWidgetState::new(theme),
            chat_input_widget_state: ChatInputWidgetState::new(theme),
            current_overlay_state: None,
            options_widget_state: OptionsWidgetState::new(theme),
            settings_widget_state: SettingsWidgetState::new(&config, &theme_config.theme_selection),
            help_widget_state: HelpWidgetState::new(theme),
            login_widget_state: LoginWidgetState::new(&config, theme),
            browser_search_widget_state: SearchWidgetState::new(TextField::LibrarySearch, theme),
            media_widget_state: MediaDirWidgetState::new(config.media_dirs, theme),
            playlist_search_widget_state: SearchWidgetState::new(TextField::PlaylistSearch, theme),
            playlist_browser_widget_state: PlaylistBrowserWidgetState::new(theme),
            video_name_widget_state: VideoNameWidgetState::new("".to_string(), theme),
            recently_widget_state: RecentlyWidgetState::new(theme),
            footer_widget_state: {
                let mut footer_widget_state = FooterWidgetState::new(theme);
                footer_widget_state.set_content(Context::Panes);
                footer_widget_state
            },
            current_browser_search: None,
            current_playlist_search: None,
            current_completion_search: None,
            current_completion_folders: None,
            current_folder_search: None,
            read_saved,
            saved_read: None,
            clipboard,
            theme_config,
            save_theme,
            state: State::Playlist,
            mode: Mode::Normal,
            prev_mode: None,
        };
        // a room is asked for on start, unless niketsu joins one itself
        if !joins_on_start {
            app.open(OverlayState::from(Login {}));
        }
        app
    }

    /// Reads the saved playlists again, away from the front end: a
    /// playlist saved in this run is among them once the read answers.
    pub fn read_saved(&mut self) {
        self.saved_read = Some(tokio::task::spawn((self.read_saved)()));
    }

    pub fn set_current_state(&mut self, state: State) {
        self.state = state;
        self.set_footer();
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
            (Mode::Overlay, Some(OverlayState::Settings(_))) => {
                match self.settings_widget_state.field() {
                    Field::Relay | Field::Port => Context::Settings,
                    Field::JoinOnStart => Context::SettingsJoinOnStart,
                    Field::KeepSharing => Context::SettingsKeepSharing,
                    Field::Theme => Context::SettingsTheme,
                }
            }
            (Mode::Overlay, Some(OverlayState::Help(_))) if self.help_widget_state.filtering() => {
                Context::HelpFilter
            }
            (Mode::Overlay, Some(overlay)) => overlay.context(),
            (Mode::Entered, _) => self.state.context(),
            (Mode::Normal, _) | (Mode::Overlay, None) => Context::Panes,
        }
    }

    /// Shows a pane as focused, entered or neither.
    fn set_pane_state(&mut self, pane: State, state: ThemeState) {
        match pane {
            State::Chat => self.chat_widget_state.set_state(state),
            State::ChatInput => self.chat_input_widget_state.set_state(state),
            State::Users => self.users_widget_state.set_state(state),
            State::Playlist => self.playlist_widget_state.set_state(state),
            State::Recently => self.recently_widget_state.set_state(state),
        }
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
    pub fn create(
        config: Config,
    ) -> (
        UserInterface,
        Pin<Box<dyn Future<Output = anyhow::Result<()>>>>,
    ) {
        let ui = UserInterface::new(&config);
        let mut view = Self::new(App::new(config), ui.model().clone());
        let handle = Box::pin(async move { view.run().await });
        (ui, handle)
    }

    /// A view of `model`. It shows from the start what the model holds
    /// from the start: who the user is.
    fn new(app: App, model: UiModel) -> Self {
        let mut view = Self {
            app,
            model,
            running: true,
        };
        view.show_users();
        view.show_chat();
        view
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut terminal = Self::setup_terminal().expect("tui setup failed");
        let mut event = EventStream::new();
        let mut tick_rate = tokio::time::interval(Duration::from_millis(50));
        let notify = self.model.notify.clone();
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
                    self.handle_event(ct_event);
                    needs_update = true;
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
                Some(found) = OptionFuture::from(self.app.current_completion_search.as_mut()) => {
                    self.app.command_input_widget_state.answer(found);
                    self.app.current_completion_search = None;
                    needs_update = true;
                }
                Some(found) = OptionFuture::from(self.app.current_completion_folders.as_mut()) => {
                    self.app.command_input_widget_state.answer_folders(found);
                    self.app.current_completion_folders = None;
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
                _ = notify.notified() => {
                    self.handle_notify();
                        needs_update = true;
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

    /// The mouse is not asked for: no mouse event is handled, and a terminal
    /// that reports the mouse no longer selects text with it.
    fn enter_screen(out: &mut impl io::Write) -> io::Result<()> {
        execute!(out, EnterAlternateScreen)
    }

    fn leave_screen(out: &mut impl io::Write) -> io::Result<()> {
        execute!(out, LeaveAlternateScreen)
    }

    fn handle_event(&mut self, ct_event: Option<Result<Event, std::io::Error>>) {
        if let Some(Ok(Event::Key(key))) = ct_event
            && key.kind == KeyEventKind::Press
        {
            self.press(key);
        }
    }

    pub fn transition_enter(&mut self, state: State) {
        self.transition(state);
        self.enter_widget();
    }

    pub(crate) fn enter_widget(&mut self) {
        self.app.set_mode(Mode::Entered);
        self.highlight();
    }

    /// Takes in what core has published since the last time. What a pane
    /// shows is worked out by core from several of its values, so it is
    /// shown anew when any of them changed.
    fn handle_notify(&mut self) {
        let model = &self.model;
        let running = model.running.changed();
        let library = model.file_database.changed();
        let scan = model.file_database_status.changed();
        let playlist = model.playlist.changed();
        let playing = model.playing_video.changed();
        let messages = model.messages.changed();
        let users = model.user_list.changed();
        let user = model.user.changed();
        let room = model.room_status.changed();
        let sharing = model.video_share.changed();
        let config = model.config.changed();

        if running {
            self.running = self.model.running.get_inner();
        }
        if library {
            let library = self.model.file_database.get_inner();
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
            let playlist = self.model.playlist.get_inner();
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
            let sharing = self.model.video_share.get_inner();
            self.app.playlist_widget_state.set_video_share(sharing);
        }
        // the forms that stay open after a change show what core has made
        // of it; the join form is filled when it opens
        if config {
            let config = self.model.config.get_inner();
            self.app.settings_widget_state.follow(&config);
            self.app.media_widget_state.set_paths(config.media_dirs);
        }
    }

    /// Lists above the command line what fits what is typed into it: the
    /// actions, or what the action typed can be done to, as the TUI has
    /// them now. The videos of the library are searched for first.
    pub(crate) fn offer_completions(&mut self) {
        let line = self.app.command_input_widget_state.get_input();
        let playlist = self.model.playlist.get_inner_arc();
        let config = self.model.config.get_inner_arc();
        let names = Names {
            playlist: &playlist,
            folders: &config.media_dirs,
        };
        // once the line names an action, the list says what it takes, and
        // which of that is typed
        let (title, about) = match command::typing(&line) {
            Typing::Action { .. } => (Action::OpenCommandLine.label(), None),
            Typing::Argument { action, index, .. } => {
                let typing = (index < action.parameters().len()).then_some(index);
                (action.label(), Some(About { action, typing }))
            }
        };
        self.app.current_completion_search = None;
        self.app.current_completion_folders = None;
        let state = &mut self.app.command_input_widget_state;
        match command::fits(&line, names) {
            Fits::These(candidates) => state.offer(title, about, candidates),
            Fits::Nothing => state.offer_nothing(title, about),
            Fits::Library { from, query } => {
                state.wait(title, about, from);
                let library = self.model.file_database.get_inner();
                self.app.current_completion_search = Some(library.fuzzy_search(query));
            }
            Fits::Folders { from, typed } => {
                state.wait(title, about, from);
                self.app.current_completion_folders = Some(FolderSearch::new(typed));
            }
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
        let progress = self.model.file_database_status.get_inner();
        let videos = self.model.file_database.get_inner_arc().len();
        let status = LibraryStatus::new(progress, videos);
        self.app.database_widget_state.set_status(status);
    }

    /// Shows the playlist as the model has it now: also right after an
    /// edit, which the model shows before the room has taken it.
    pub(crate) fn show_playlist(&mut self) {
        let playlist = self.model.playlist.get_inner();
        let playing = self.model.playing_video.get_inner_arc();
        let library = self.model.file_database.get_inner_arc();
        let rows = PlaylistRow::all(&playlist, playing.as_ref().as_ref(), &library);
        self.app.playlist_widget_state.set_playlist(playlist, rows);
    }

    fn show_chat(&mut self) {
        let me = self.model.user.get_inner_arc();
        let messages = self.model.messages.get_inner_arc();
        let lines = messages
            .iter()
            .map(|message| ChatLine::new(message, &me.name));
        self.app.chat_widget_state.set_lines(lines.collect());
    }

    fn show_users(&mut self) {
        let me = self.model.user.get_inner_arc();
        let users = self.model.user_list.get_inner_arc();
        let room = self.model.room_status.get_inner();
        let rows = UserRow::all(&users, &me);
        self.app.users_widget_state.set_users(rows, room);
    }

    fn render(f: &mut Frame, app: &mut App) {
        let panes = Panes::of(f.area());

        f.render_stateful_widget(
            DatabaseWidget,
            panes.database,
            &mut app.database_widget_state,
        );

        f.render_stateful_widget(
            RecentlyWidget,
            panes.recently,
            &mut app.recently_widget_state,
        );

        f.render_stateful_widget(
            PlaylistWidget,
            panes.playlist,
            &mut app.playlist_widget_state,
        );

        f.render_stateful_widget(UsersWidget, panes.users, &mut app.users_widget_state);

        f.render_stateful_widget(ChatWidget {}, panes.chat, &mut app.chat_widget_state);

        f.render_stateful_widget(
            ChatInputWidget {},
            panes.chat_input,
            &mut app.chat_input_widget_state,
        );

        match (app.mode, &app.current_overlay_state) {
            (Mode::Overlay, Some(OverlayState::Command(overlay))) => {
                overlay.clone().render(f, app);
            }
            (Mode::Overlay, Some(overlay)) => {
                f.render_stateful_widget(FooterWidget, panes.footer, &mut app.footer_widget_state);
                overlay.clone().render(f, app);
            }
            _ => {
                f.render_stateful_widget(FooterWidget, panes.footer, &mut app.footer_widget_state);
            }
        }
    }

    pub fn transition(&mut self, to: State) {
        let from = self.app.state;
        self.app.set_pane_state(from, ThemeState::Unfocused);
        self.app.state = to;
        self.app.set_pane_state(to, ThemeState::Focused);
    }

    pub fn highlight(&mut self) {
        self.app.set_pane_state(self.app.state, ThemeState::Entered);
    }

    pub fn hover_highlight(&mut self) {
        self.app.set_pane_state(self.app.state, ThemeState::Focused);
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
        self.update_theme();
    }

    //TODO: consider putting this into some globally mutable state?
    pub fn update_theme(&mut self) {
        let theme_selection: ThemeSelection = self.app.theme_config.clone().into();
        let theme = theme_selection.theme();
        self.app.chat_widget_state.set_theme(theme);
        self.app.database_widget_state.set_theme(theme);
        self.app.users_widget_state.set_theme(theme);
        self.app.playlist_widget_state.set_theme(theme);
        self.app.command_input_widget_state.set_theme(theme);
        self.app.chat_input_widget_state.set_theme(theme);
        self.app.options_widget_state.set_theme(theme);
        self.app.help_widget_state.set_theme(theme);
        self.app.login_widget_state.set_theme(theme);
        self.app.media_widget_state.set_theme(theme);
        self.app.browser_search_widget_state.set_theme(theme);
        self.app.playlist_search_widget_state.set_theme(theme);
        self.app.playlist_browser_widget_state.set_theme(theme);
        self.app.recently_widget_state.set_theme(theme);
        self.app.footer_widget_state.set_theme(theme);
        self.app.set_footer();
        self.app.video_name_widget_state.set_theme(theme);
        self.app.settings_widget_state.set_theme(theme);
    }
}
