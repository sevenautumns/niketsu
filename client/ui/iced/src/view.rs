use std::hash::Hash;
use std::pin::Pin;
use std::sync::Arc;

use futures::Future;
use iced::advanced::subscription::Recipe;
use iced::widget::pane_grid;
use iced::{Element, Event, Settings, Subscription, Task, Theme, event, window};
use niketsu_core::config::Config;
use niketsu_core::log_err;
use niketsu_core::playlist::Video;
use niketsu_core::playlist::file::{PlaylistBrowser, SavedReader};
use niketsu_core::room::HistorySteps;
use niketsu_core::ui::{
    ChatLine, LibraryStatus, NAME, PlaylistRow, UiModel, UserInterface, UserRow, can_share_video,
    can_stream_from_user,
};
use niketsu_core::user::UserStatus;
use tokio::sync::Notify;

use super::message::Message;
use super::widget::chat::ChatWidgetState;
use super::widget::database::DatabaseWidgetState;
use super::widget::playlist::{self, PlaylistWidgetState};
use super::widget::rooms::UsersWidgetState;
use super::widget::settings::SettingsWidgetState;
use super::{PreExistingTokioRuntime, main_window};
use crate::config::{IcedConfig, IcedConfigSaver};
use crate::main_window::PaneKind;
use crate::message::{KeyPress, MessageHandler, ModelChanged, ShiftHeld};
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
    /// The playing video the playlist was last scrolled to.
    playing_followed: Option<Video>,
    /// A name a list cuts, shown in full on what is open.
    pub full_name: Option<String>,
}

impl ViewModel {
    pub fn new(flags: Flags) -> Self {
        let panes = pane_grid::State::with_configuration(pane_grid::Configuration::Split {
            axis: pane_grid::Axis::Vertical,
            ratio: flags.iced_config.pane_ratio,
            a: Box::new(pane_grid::Configuration::Pane(PaneKind::Chat)),
            b: Box::new(pane_grid::Configuration::Pane(PaneKind::Controls)),
        });
        // a room is asked for on start, unless it is joined without asking
        let config = flags.ui_model.config.get_inner_arc();
        let mut settings = SettingsWidgetState::new(&config);
        if !config.joins_on_start() {
            settings.open(&config);
        }
        let mut view_model = Self {
            model: flags.ui_model,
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
            playing_followed: None,
            full_name: None,
        };
        // what the model holds from the start is shown from the start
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

    pub fn user(&self) -> UserStatus {
        self.model.user.get_inner()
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

    /// Takes over what changed in the model. What core describes (the chat,
    /// the users, the library, the playlist) is described anew when any
    /// value it is made of changed. A search of the playlist that is open
    /// looks through the new one, and the recently added videos, while
    /// they are shown, are those of the new library.
    pub fn update_from_inner_model(&mut self) -> Task<Message> {
        let model = &self.model;
        let library = model.file_database.changed();
        let scan = model.file_database_status.changed();
        let messages = model.messages.changed();
        let users = model.user_list.changed();
        let user = model.user.changed();
        let room = model.room_status.changed();
        let playlist = model.playlist.changed();
        let playing = model.playing_video.changed();
        let config = model.config.changed();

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
        let follow_playing = match playing {
            true => self.follow_playing(),
            false => Task::none(),
        };
        if config {
            let config = self.model.config.get_inner_arc();
            self.settings_widget_state.follow(&config);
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

    /// Scrolls the playlist to the playing video when the room moves on to
    /// another one, so that the playlist shows what plays. Core tells the
    /// window of the playing video again after the user's own changes; the
    /// same video again scrolls nothing, so the playlist stays where the
    /// user had it.
    fn follow_playing(&mut self) -> Task<Message> {
        let playing = self.model.playing_video.get_inner();
        if playing == self.playing_followed {
            return Task::none();
        }
        self.playing_followed = playing.clone();
        match playing {
            Some(_) => reveal(self.playlist_widget_state.playing_list()),
            None => Task::none(),
        }
    }

    fn show_playlist(&mut self) {
        let playlist = self.model.playlist.get_inner();
        let playing = self.model.playing_video.get_inner_arc();
        let library = self.model.file_database.get_inner_arc();
        let rows = PlaylistRow::all(&playlist, playing.as_ref().as_ref(), &library);
        self.playlist_widget_state.show(playlist, rows);
    }

    fn show_library(&mut self) {
        let progress = self.model.file_database_status.get_inner();
        let videos = self.model.file_database.get_inner_arc().len();
        let status = LibraryStatus::new(progress, videos);
        self.database_widget_state.set_status(status);
    }

    fn show_chat(&mut self) {
        let me = self.model.user.get_inner_arc();
        let messages = self.model.messages.get_inner_arc();
        let lines = messages
            .iter()
            .map(|message| ChatLine::new(message, &me.name));
        self.chat_widget_state.set_lines(lines.collect());
    }

    fn show_users(&mut self) {
        let me = self.model.user.get_inner_arc();
        let users = self.model.user_list.get_inner_arc();
        let room = self.model.room_status.get_inner();
        let rows = UserRow::all(&users, &me);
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
        let playing = self.model.playing_video.get_inner_arc();
        let library = self.model.file_database.get_inner_arc();
        can_share_video(playing.as_ref().as_ref(), &library)
    }

    /// Whether core says a change of the playlist can be undone, and one
    /// redone: the buttons for them are offered then.
    pub fn playlist_steps(&self) -> HistorySteps {
        self.model.playlist_steps.get_inner()
    }

    pub fn is_sharing(&self) -> bool {
        self.model.video_share.get_inner()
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
    pub fn create(
        config: Config,
    ) -> (
        UserInterface,
        Pin<Box<dyn Future<Output = anyhow::Result<()>>>>,
    ) {
        let ui = UserInterface::new(&config);
        let flags = Flags {
            iced_config: IcedConfig::load_or_default(),
            save_iced_config: IcedConfig::save,
            ui_model: ui.model().clone(),
            read_saved: PlaylistBrowser::read,
            pick_folder: browse::system,
        };
        let view = Box::pin(async {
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
        });
        (ui, view)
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
        let notify = self.view_model.model.notify.clone();
        let model_subscription = ModelSubscription { notify };
        Subscription::batch([
            iced::advanced::subscription::from_recipe(model_subscription),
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

pub struct ModelSubscription {
    notify: Arc<Notify>,
}

impl Recipe for ModelSubscription {
    type Output = Message;

    fn hash(&self, state: &mut iced::advanced::subscription::Hasher) {
        std::any::TypeId::of::<Self>().hash(state)
    }

    fn stream(
        self: Box<Self>,
        _: iced::advanced::subscription::EventStream,
    ) -> futures::stream::BoxStream<'static, Self::Output> {
        Box::pin(futures::stream::unfold(self, |s| async {
            s.notify.notified().await;
            Some((ModelChanged.into(), s))
        }))
    }
}
