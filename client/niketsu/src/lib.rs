//! niketsu as a library: the room, the network and what a user is shown,
//! for a platform to put a player and a user interface on.
//!
//! [`Niketsu::builder`] is the one way to start it. A platform hands in
//! what is its own, the [player](player::MediaPlayerTrait), the
//! [library of videos](file_database::FileDatabaseTrait) and the
//! [storage](storage::Storage), and gets a [`UiModel`] for its front ends and a
//! future to run. The future needs a tokio runtime with time and I/O, which
//! is the platform's: nothing here makes one or asks for a certain thread.
//! niketsu runs until the future ends or is dropped, and every front end
//! learns of it from the model.
//!
//! The feature `files`, on by default, has a library in folders and a storage
//! in files. A browser is built for without it, and runs the future on its
//! own loop in place of tokio's.
//!
//! ```no_run
//! use niketsu::Niketsu;
//! use niketsu::config::Config;
//! use niketsu::file_database::FileDatabase;
//! use niketsu::player::MediaPlayerTrait;
//! use niketsu::storage::Storage;
//!
//! async fn start(
//!     player: impl MediaPlayerTrait + 'static,
//!     storage: impl Storage + 'static,
//! ) -> anyhow::Result<()> {
//!     let (mut ui, run) = Niketsu::builder()
//!         .player(Box::new(|_fetch| Ok(Box::new(player))))
//!         .file_database(Box::new(FileDatabase::new(&["/videos".into()])))
//!         .config(Config::default())
//!         .storage(Box::new(storage))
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
use niketsu_core::video_provider::VideoProvider;
pub use niketsu_core::{
    chunk, config, file_database, fuzzy, logging, player, playlist, room, storage, stream, ui,
    user, util,
};
use typed_builder::TypedBuilder;

use crate::chunk::{FetchRoute, ProvideRoute};
use crate::config::Config;
use crate::file_database::FileDatabaseTrait;
use crate::logging::ChatLogger;
use crate::player::MediaPlayerTrait;
use crate::storage::Storage;
use crate::ui::UiModel;

/// Makes the player, which reads the videos other users share over the route
/// it is given, through a [`Reader`](stream::Reader).
pub type PlayerMaker = Box<dyn FnOnce(FetchRoute) -> anyhow::Result<Box<dyn MediaPlayerTrait>>>;

/// What a front end has of niketsu, and niketsu itself, to be run. It fails
/// if the player cannot be made.
pub type Built = anyhow::Result<(UiModel, BoxFuture<'static, ()>)>;

/// What a platform brings.
#[derive(TypedBuilder)]
#[builder(build_method(into = Built))]
pub struct Niketsu {
    player: PlayerMaker,
    file_database: Box<dyn FileDatabaseTrait>,
    #[builder(default)]
    chat_logger: Option<ChatLogger>,
    config: Config,
    storage: Box<dyn Storage>,
    /// Whether users in the same network find each other there, by mDNS.
    /// iOS allows it only to an app with the entitlement for multicast.
    #[builder(default = true)]
    local_network: bool,
    /// The actions the platform cannot do, which nothing offers there: a
    /// page cannot share a video, for one. None, unless it says so.
    #[builder(default)]
    cannot: &'static [ui::Action],
}

impl From<Niketsu> for Built {
    fn from(platform: Niketsu) -> Self {
        let fetch = FetchRoute::default();
        let provide = ProvideRoute::default();
        let player = (platform.player)(fetch.clone())?;
        let video_provider = VideoProvider::new(provide.clone());
        let mut communicator = P2PCommunicator::new(fetch, provide);
        if !platform.local_network {
            communicator = communicator.without_mdns();
        }
        let (core, ui) = CoreBuilder::builder()
            .player(player)
            .video_provider(Box::new(video_provider))
            .communicator(Box::new(communicator))
            .file_database(platform.file_database)
            .chat_logger(platform.chat_logger)
            .config(platform.config)
            .storage(platform.storage)
            .cannot(platform.cannot)
            .build();
        Ok((ui, core.run().boxed()))
    }
}
