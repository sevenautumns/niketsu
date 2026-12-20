use n0_future::time::Instant;
use typed_builder::TypedBuilder;

use crate::communicator::CommunicatorTrait;
use crate::config::Config;
use crate::file_database::FileDatabaseTrait;
use crate::logging::ChatLogger;
use crate::player::MediaPlayerTrait;
use crate::room::{Authority, Followed, Role, RoomState};
use crate::storage::Storage;
use crate::ui::{self, UiModel};
use crate::user::User;
use crate::video_provider::VideoProviderTrait;
use crate::{Core, CoreModel};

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
    /// Without a default, so that whoever builds a core says where it keeps
    /// things: the user's files in the program, nowhere in a test. A test
    /// cannot read or write the user's data by leaving it out.
    storage: Box<dyn Storage>,
    /// The actions the platform cannot do: none, unless it says so.
    #[builder(default)]
    cannot: &'static [ui::Action],
}

impl From<CoreBuilder> for CoreAndUi {
    fn from(builder: CoreBuilder) -> Self {
        let offered = ui::Offered::all_but(builder.cannot);
        let (front_end, ui, ui_events) = ui::channel(&builder.config, offered);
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
            storage: builder.storage,
            saved_read: None,
            chat_logger: builder.chat_logger,
            video_provider: builder.video_provider,
            ready: false,
            running: true,
        };
        (Core { model }, front_end)
    }
}
