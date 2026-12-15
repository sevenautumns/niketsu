use std::hash::{Hash, Hasher};
use std::sync::Arc;

use futures::{Stream, StreamExt, stream};
use iced::widget::pane_grid;
use iced::{Element, Event, Settings, Subscription, Task, Theme, event, window};
use niketsu_core::log_err;
use niketsu_core::playlist::Playlist;
use niketsu_core::playlist::file::{PlaylistBrowser, SavedReader};
use niketsu_core::room::HistorySteps;
use niketsu_core::ui::{
    ChatLine, LibraryStatus, NAME, PlaylistRow, UiModel, UiState, UserRow, can_share_video,
    can_stream_from_user,
};
use niketsu_core::user::UserStatus;
use tokio::sync::watch;
use tokio_stream::wrappers::WatchStream;

use super::message::Message;
use super::widget::chat::ChatWidgetState;
use super::widget::database::DatabaseWidgetState;
use super::widget::playlist::{self, PlaylistWidgetState};
use super::widget::rooms::UsersWidgetState;
use super::widget::settings::SettingsWidgetState;
use super::{PreExistingTokioRuntime, main_window};
use crate::config::{IcedConfig, IcedConfigSaver};
use crate::main_window::PaneKind;
use crate::message::{CoreStopped, KeyPress, MessageHandler, ShiftHeld, StateChanged};
use crate::perform::Place;
use crate::shortcuts::Key;
use crate::styling::text_size;
use crate::widget::browse::{self, FolderPicker};
use crate::widget::help::HelpState;
use crate::widget::operation::reveal;
use crate::widget::search::message::{SavedPlaylistsRead, search as search_for};
use crate::widget::search::{self, Search, SearchState};
use crate::widget::{full_name, help, modal, settings};

#[derive(Debug)]
pub struct ViewModel {
    pub model: UiModel,
    /// What core showed when it last told the window: what is in it.
    pub shown: UiState,
    /// What is the window's own: its theme and the split of its panes.
    pub iced_config: IcedConfig,
    save_iced_config: IcedConfigSaver,
    pub settings_widget_state: SettingsWidgetState,
    pub users_widget_state: UsersWidgetState,
    pub playlist_widget_state: PlaylistWidgetState,
    pub chat_widget_state: ChatWidgetState,
    pub database_widget_state: DatabaseWidgetState,
    /// The search of the library, the one of the playlist, the recently
    /// added videos, and the search of the saved playlists.
    pub file_search_widget_state: SearchState,
    pub playlist_search_widget_state: SearchState,
    pub recently_added_widget_state: SearchState,
    pub saved_playlists_widget_state: SearchState,
    /// The playlists saved from the user's rooms, as they were when they
    /// were last read: none until they are.
    pub saved_playlists: PlaylistBrowser,
    /// Where the saved playlists are read from, as they start and as
    /// their list opens.
    pub read_saved: SavedReader,
    /// What asks the user for a library folder: the system's dialog.
    pub pick_folder: FolderPicker,
    /// Whether the help lies on the window.
    pub help: HelpState,
    pub panes: pane_grid::State<PaneKind>,
    /// Whether a click on a row of a list selects up to that row, where it
    /// picks the row alone otherwise: while Shift is held.
    pub selects_several: bool,
    /// A name a list cuts, shown in full on what is open.
    pub full_name: Option<String>,
}

impl ViewModel {
    pub fn new(mut flags: Flags) -> Self {
        let shown = flags.ui_model.state.borrow_and_update().clone();
        let panes = pane_grid::State::with_configuration(pane_grid::Configuration::Split {
            axis: pane_grid::Axis::Vertical,
            ratio: flags.iced_config.pane_ratio,
            a: Box::new(pane_grid::Configuration::Pane(PaneKind::Chat)),
            b: Box::new(pane_grid::Configuration::Pane(PaneKind::Controls)),
        });
        // a room is asked for on start, unless it is joined without asking
        let mut settings = SettingsWidgetState::new(&shown.config);
        if !shown.config.joins_on_start() {
            settings.open(&shown.config);
        }
        let mut view_model = Self {
            model: flags.ui_model,
            shown,
            iced_config: flags.iced_config,
            save_iced_config: flags.save_iced_config,
            settings_widget_state: settings,
            users_widget_state: Default::default(),
            playlist_widget_state: Default::default(),
            chat_widget_state: Default::default(),
            database_widget_state: Default::default(),
            file_search_widget_state: Default::default(),
            playlist_search_widget_state: Default::default(),
            recently_added_widget_state: Default::default(),
            saved_playlists_widget_state: Default::default(),
            saved_playlists: Default::default(),
            read_saved: flags.read_saved,
            pick_folder: flags.pick_folder,
            help: HelpState::default(),
            panes,
            selects_several: false,
            full_name: None,
        };
        // what core shows from the start is there from the start
        view_model.show_library();
        view_model.show_chat();
        view_model.show_users();
        view_model.show_playlist();
        view_model
    }

    pub fn view(&self) -> Element<'_, Message> {
        let base = main_window::view(self);
        let overlay = match self.opened() {
            Place::Window | Place::FullName => None,
            Place::Settings => Some(settings::view(
                &self.settings_widget_state,
                &self.iced_config.theme,
            )),
            Place::Search(of) => Some(search::view(of, self.search(of))),
            Place::VideoMenu => Some(playlist::context_view(&self.playlist_widget_state)),
            Place::Help => Some(help::view(&self.help)),
        };
        // always two layers, so that showing a name changes the shape of
        // the tree above what is open, and of nothing below
        let full_name = self.full_name.as_deref().map(full_name::view);
        modal(modal(base, overlay), full_name)
    }

    /// Writes down what is the window's own. Core does the same for the
    /// config; nothing of either waits for the user to save it.
    pub fn save_own(&self) {
        log_err!((self.save_iced_config)(&self.iced_config));
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        message.handle(self)
    }

    pub fn user(&self) -> &UserStatus {
        &self.shown.user
    }

    pub fn search(&self, search: Search) -> &SearchState {
        match search {
            Search::Library => &self.file_search_widget_state,
            Search::Playlist => &self.playlist_search_widget_state,
            Search::Recent => &self.recently_added_widget_state,
            Search::Saved => &self.saved_playlists_widget_state,
        }
    }

    pub fn search_mut(&mut self, search: Search) -> &mut SearchState {
        match search {
            Search::Library => &mut self.file_search_widget_state,
            Search::Playlist => &mut self.playlist_search_widget_state,
            Search::Recent => &mut self.recently_added_widget_state,
            Search::Saved => &mut self.saved_playlists_widget_state,
        }
    }

    /// Takes over what core shows `now`. What core describes (the chat, the
    /// users, the library, the playlist) is described anew when any part of
    /// the state it is made of changed. A search of the playlist that is
    /// open looks through the new one, and the recently added videos, while
    /// they are shown, are those of the new library.
    pub fn follow_core(&mut self, now: UiState) -> Task<Message> {
        let before = std::mem::replace(&mut self.shown, now);
        let shown = &self.shown;
        let library = !Arc::ptr_eq(&shown.file_database, &before.file_database);
        let scan = shown.file_database_status != before.file_database_status;
        let messages = !Arc::ptr_eq(&shown.messages, &before.messages);
        let users = !Arc::ptr_eq(&shown.user_list, &before.user_list);
        let user = shown.user != before.user;
        let room = shown.room_status != before.room_status;
        let playlist = !Arc::ptr_eq(&shown.playlist, &before.playlist);
        let playing = shown.playing_video != before.playing_video;
        let config = !Arc::ptr_eq(&shown.config, &before.config);

        if library || scan {
            self.show_library();
        }
        if messages || user {
            self.show_chat();
        }
        if users || user || room {
            self.show_users();
        }
        if playlist || playing || library {
            self.show_playlist();
        }
        // the playlist shows what plays when the room moves on to another
        // video, and stays where the user has it otherwise
        let follow_playing = match playing && self.shown.playing_video.is_some() {
            true => reveal(self.playlist_widget_state.playing_list()),
            false => Task::none(),
        };
        if config {
            self.settings_widget_state.follow(&self.shown.config);
        }
        let looked_through = [
            (Search::Library, library),
            (Search::Playlist, playlist),
            (Search::Recent, library),
        ];
        let anew: Vec<Search> = looked_through
            .into_iter()
            .filter(|(of, changed)| *changed && self.search(*of).is_active())
            .map(|(of, _)| of)
            .collect();
        let searches = anew.into_iter().map(|of| search_for(of, self));
        Task::batch(searches.chain([follow_playing]))
    }

    fn show_playlist(&mut self) {
        let playlist = Playlist::clone(&self.shown.playlist);
        let playing = self.shown.playing_video.as_ref();
        let rows = PlaylistRow::all(&playlist, playing, &self.shown.file_database);
        self.playlist_widget_state.show(playlist, rows);
    }

    fn show_library(&mut self) {
        let progress = self.shown.file_database_status;
        let videos = self.shown.file_database.len();
        let status = LibraryStatus::new(progress, videos);
        self.database_widget_state.set_status(status);
    }

    fn show_chat(&mut self) {
        let me = &self.shown.user.name;
        let lines = self.shown.messages.iter();
        let lines = lines.map(|message| ChatLine::new(message, me));
        self.chat_widget_state.set_lines(lines.collect());
    }

    fn show_users(&mut self) {
        let rows = UserRow::all(&self.shown.user_list, &self.shown.user);
        let room = self.shown.room_status.clone();
        self.users_widget_state.set_users(rows, room);
    }

    /// Whether another user shares the playing video and this one has no
    /// file for it: core says so, and the button to stream is offered then.
    pub fn can_stream(&self) -> bool {
        can_stream_from_user(
            self.playlist_widget_state.rows(),
            self.users_widget_state.rows(),
        )
    }

    /// Whether a video plays that this user has a file of: core says so,
    /// and the button to share is offered then.
    pub fn can_share(&self) -> bool {
        let playing = self.shown.playing_video.as_ref();
        can_share_video(playing, &self.shown.file_database)
    }

    /// Whether core says a change of the playlist can be undone, and one
    /// redone: the buttons for them are offered then.
    pub fn playlist_steps(&self) -> HistorySteps {
        self.shown.playlist_steps
    }

    pub fn is_sharing(&self) -> bool {
        self.shown.video_share
    }
}

#[derive(Clone)]
pub struct Flags {
    pub iced_config: IcedConfig,
    /// Where the window's own config goes when it changes.
    pub save_iced_config: IcedConfigSaver,
    pub ui_model: UiModel,
    /// Where the saved playlists are read from.
    pub read_saved: SavedReader,
    /// What asks the user for a library folder.
    pub pick_folder: FolderPicker,
}

pub struct View {
    view_model: ViewModel,
}

impl View {
    /// The window of the core behind `model`, which is open until the user
    /// closes it or core stops.
    pub async fn start(model: UiModel) -> anyhow::Result<()> {
        let flags = Flags {
            iced_config: IcedConfig::load_or_default(),
            save_iced_config: IcedConfig::save,
            ui_model: model,
            read_saved: PlaylistBrowser::read,
            pick_folder: browse::system,
        };
        iced::application(
            move || {
                let view_model = ViewModel::new(flags.clone());
                // the saved playlists are read as niketsu starts, and
                // again as their list opens
                let saved = Task::perform((flags.read_saved)(), |saved| {
                    SavedPlaylistsRead(saved).into()
                });
                (View { view_model }, saved)
            },
            Self::update,
            Self::view,
        )
        .settings(Settings {
            default_text_size: text_size::BODY.into(),
            ..Settings::default()
        })
        .title(NAME)
        .theme(Self::theme)
        .subscription(Self::subscription)
        .executor::<PreExistingTokioRuntime>()
        .run()
        .map_err(anyhow::Error::from)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.view_model.update(message)
    }

    fn view(&self) -> Element<'_, Message> {
        self.view_model.view()
    }

    fn theme(&self) -> Theme {
        self.view_model.iced_config.theme.clone()
    }

    fn subscription(&self) -> Subscription<Message> {
        let core = Shown(self.view_model.model.state.clone());
        Subscription::batch([
            Subscription::run_with(core, Shown::messages),
            event::listen_with(key_press),
        ])
    }
}

/// What the window is told of the keyboard: whether Shift is held, and a
/// press of a key the table of shortcuts names.
fn key_press(event: Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
            Some(ShiftHeld(modifiers.shift()).into())
        }
        Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            let key = Key::of(&key, modifiers)?;
            let captured = matches!(status, event::Status::Captured);
            Some(KeyPress { key, captured }.into())
        }
        _ => None,
    }
}

/// What core shows, as a subscription. A window has one core, so the type is
/// all the subscription is known by, and there is nothing to hash.
struct Shown(watch::Receiver<UiState>);

impl Hash for Shown {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

impl Shown {
    /// Every state after the one the window started with, as far as the
    /// window keeps up, and then that core has stopped.
    fn messages(&self) -> impl Stream<Item = Message> + use<> {
        let states = WatchStream::from_changes(self.0.clone());
        let stopped = stream::once(async { CoreStopped.into() });
        states
            .map(|state| StateChanged(state).into())
            .chain(stopped)
    }
}
