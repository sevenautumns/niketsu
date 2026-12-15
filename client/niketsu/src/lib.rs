//! niketsu as a library: the room, the network and what a user is shown,
//! for a platform to put a player and a user interface on.
//!
//! [`Niketsu::builder`] is the one way to start it. A platform hands in
//! what is its own, the player, the library of videos and where things are
//! saved, and gets a [`UiModel`] for its front ends and a
//! future to run. The future needs a tokio runtime with time and I/O, which
//! is the platform's: nothing here makes one or asks for a certain thread.
//! niketsu runs until the future ends or is dropped, and every front end
//! learns of it from the model.
//!
//! ```no_run
//! use niketsu::Niketsu;
//! use niketsu::config::Config;
//! use niketsu::file_database::FileDatabase;
//! use niketsu::player::MediaPlayerTrait;
//!
//! async fn start(player: impl MediaPlayerTrait + 'static) -> anyhow::Result<()> {
//!     let (mut ui, run) = Niketsu::builder()
//!         .player(Box::new(|_fetch| Ok(Box::new(player))))
//!         .file_database(Box::new(FileDatabase::new(vec!["/videos".into()])))
//!         .config(Config::default())
//!         .saved_playlist(|_room| None)
//!         .save_playlist(|_room, _playlist| {})
//!         .save_config(|_config| Ok(()))
//!         .build()?;
//!     tokio::spawn(run);
//!
//!     ui.join_room("max".into(), "lounge".into(), "secret".into());
//!     while ui.state.changed().await.is_ok() {
//!         let shown = ui.state.borrow_and_update().clone();
//!         println!("{} videos", shown.playlist.len());
//!     }
//!     Ok(())
//! }
//! ```

use futures::FutureExt;
use futures::future::BoxFuture;
use niketsu_communicator::P2PCommunicator;
use niketsu_core::builder::CoreBuilder;
pub use niketsu_core::{
    ConfigSaver, PlaylistSaver, SavedPlaylistLoader, chunk, config, file_database, logging, player,
    playlist, room, stream, ui, user, video_provider,
};
use typed_builder::TypedBuilder;

use crate::chunk::{FetchRoute, ProvideRoute};
use crate::config::Config;
use crate::file_database::FileDatabaseTrait;
use crate::logging::ChatLogger;
use crate::player::MediaPlayerTrait;
use crate::ui::UiModel;
use crate::video_provider::{VideoProvider, VideoProviderTrait};

/// Makes the player, which reads the videos other users share over the route
/// it is given, through a [`Reader`](stream::Reader).
pub type PlayerMaker = Box<dyn FnOnce(FetchRoute) -> anyhow::Result<Box<dyn MediaPlayerTrait>>>;

/// Makes what serves the shared video to the other users, over the route it
/// is given.
pub type VideoProviderMaker = Box<dyn FnOnce(ProvideRoute) -> Box<dyn VideoProviderTrait>>;

/// What a front end has of niketsu, and niketsu itself, to be run. It fails
/// if the player cannot be made.
pub type Built = anyhow::Result<(UiModel, BoxFuture<'static, ()>)>;

/// What a platform brings.
#[derive(TypedBuilder)]
#[builder(build_method(into = Built))]
pub struct Niketsu {
    player: PlayerMaker,
    file_database: Box<dyn FileDatabaseTrait>,
    /// The one that reads a file by its path, unless the platform has
    /// another.
    #[builder(default = Box::new(|route| Box::new(VideoProvider::new(route))))]
    video_provider: VideoProviderMaker,
    #[builder(default)]
    chat_logger: Option<ChatLogger>,
    config: Config,
    /// None of these three has a default, so that the platform says where
    /// the user's data is.
    saved_playlist: SavedPlaylistLoader,
    save_playlist: PlaylistSaver,
    save_config: ConfigSaver,
}

impl From<Niketsu> for Built {
    fn from(platform: Niketsu) -> Self {
        let fetch = FetchRoute::default();
        let provide = ProvideRoute::default();
        let player = (platform.player)(fetch.clone())?;
        let (core, ui) = CoreBuilder::builder()
            .player(player)
            .video_provider((platform.video_provider)(provide.clone()))
            .communicator(Box::new(P2PCommunicator::new(fetch, provide)))
            .file_database(platform.file_database)
            .chat_logger(platform.chat_logger)
            .config(platform.config)
            .saved_playlist(platform.saved_playlist)
            .save_playlist(platform.save_playlist)
            .save_config(platform.save_config)
            .build();
        Ok((ui, core.run().boxed()))
    }
}
