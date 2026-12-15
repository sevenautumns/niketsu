use tokio::time::Instant;
use typed_builder::TypedBuilder;

use crate::communicator::CommunicatorTrait;
use crate::config::Config;
use crate::file_database::FileDatabaseTrait;
use crate::logging::ChatLogger;
use crate::player::MediaPlayerTrait;
use crate::room::{Authority, Followed, Role, RoomState};
use crate::ui::{self, UiModel};
use crate::user::User;
use crate::video_provider::VideoProviderTrait;
use crate::{ConfigSaver, Core, CoreModel, PlaylistSaver, SavedPlaylistLoader};

/// The core to run, and what a front end has of it. The model can be cloned
/// for as many front ends as there are.
pub type CoreAndUi = (Core, UiModel);

#[derive(TypedBuilder)]
#[builder(build_method(into = CoreAndUi))]
pub struct CoreBuilder {
    player: Box<dyn MediaPlayerTrait>,
    communicator: Box<dyn CommunicatorTrait>,
    file_database: Box<dyn FileDatabaseTrait>,
    video_provider: Box<dyn VideoProviderTrait>,
    #[builder(default)]
    chat_logger: Option<ChatLogger>,
    config: Config,
    /// None of the three below has a default, so that whoever builds a
    /// core says where its files are: the user's in the program
    /// (`PlaylistBrowser::latest_for_room`, `PlaylistBrowser::save`,
    /// [`Config::save`]), nowhere in a test. A test cannot read or write
    /// the user's data by leaving one out.
    saved_playlist: SavedPlaylistLoader,
    save_playlist: PlaylistSaver,
    save_config: ConfigSaver,
}

impl From<CoreBuilder> for CoreAndUi {
    fn from(builder: CoreBuilder) -> Self {
        let (front_end, ui, ui_events) = ui::channel(&builder.config);
        // in no room, the core is the authority over a room of one
        let mut state = RoomState::new(Instant::now());
        let me = User {
            name: builder.config.username.clone(),
            ..Default::default()
        };
        state.users.insert(builder.communicator.peer(), me);
        let model = CoreModel {
            state,
            role: Role::Authority(Authority::default()),
            followed: Followed::default(),
            communicator: builder.communicator,
            database: builder.file_database,
            player: builder.player,
            ui,
            ui_events,
            config: builder.config,
            given_name: None,
            saved_playlist: builder.saved_playlist,
            save_playlist: builder.save_playlist,
            save_config: builder.save_config,
            chat_logger: builder.chat_logger,
            video_provider: builder.video_provider,
            ready: false,
            running: true,
        };
        (Core { model }, front_end)
    }
}
