//! What is behind the face of Kotlin and Swift: an app, with tokio's
//! runtime, its files and mpv.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use niketsu::file_database::{FileDatabase, FileDatabaseTrait};
use niketsu::storage::Files;
use niketsu::ui::{Action, UiModel};
use niketsu_mpv::Mpv;
use tokio::runtime::Runtime;

use crate::passwords::{AppPasswords, Passwords};
use crate::player::{AppPlayer, Player};
use crate::screen::Screen;
use crate::videos::{AppVideos, Videos};
use crate::{Platform, StartError};

/// What an app cannot do: nothing a desktop can.
pub(crate) const CANNOT: &[Action] = &[];

/// What a running niketsu has in an app.
pub(crate) struct Running {
    /// Nothing where the app brought a player.
    pub(crate) screen: Option<Arc<Screen>>,
    /// There until this is dropped.
    pub(crate) runtime: Option<Runtime>,
}

impl Drop for Running {
    /// The last one who has this may be on a thread of the runtime, which
    /// may not wait for the others.
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// Starts niketsu as [`Niketsu::start`](crate::Niketsu::start) says.
pub(crate) fn start(
    platform: Platform,
    player: Option<Arc<dyn Player>>,
    videos: Option<Arc<dyn Videos>>,
    passwords: Option<Arc<dyn Passwords>>,
) -> Result<(Running, UiModel), StartError> {
    #[cfg(target_os = "android")]
    crate::android::ensure_attached()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)?;
    // the scan of the library starts with it
    let _in_runtime = runtime.enter();
    let storage = Files::new(
        Path::new(&platform.config_folder),
        Path::new(&platform.data_folder),
        Box::new(AppPasswords(passwords)),
    );
    let config = storage.load_config();
    let library: Box<dyn FileDatabaseTrait> = match videos {
        Some(videos) => Box::new(AppVideos::new(videos, config.media_dirs.clone())),
        None => Box::new(FileDatabase::new(&config.media_dirs)),
    };
    #[cfg(target_os = "android")]
    let data = std::path::PathBuf::from(&platform.data_folder);
    let screen = Arc::new(OnceLock::new());
    let made = screen.clone();
    let (ui, run) = niketsu::Niketsu::builder()
        .player(Box::new(move |fetch| {
            if let Some(player) = player {
                return Ok(Box::new(AppPlayer::new(player, fetch)));
            }
            let mpv = Mpv::embedded(fetch)?;
            #[cfg(target_os = "android")]
            if let Err(error) = crate::android::certificates(&data).and_then(|it| mpv.trust(&it)) {
                tracing::warn!(%error, "mpv plays no video of the web");
            }
            made.get_or_init(|| Arc::new(Screen::new(mpv.screen())));
            Ok(Box::new(mpv))
        }))
        .file_database(library)
        .config(config)
        .storage(Box::new(storage))
        .local_network(platform.local_network)
        .cannot(CANNOT)
        .build()?;
    runtime.spawn(run);
    drop(_in_runtime);
    let running = Running {
        screen: screen.get().cloned(),
        runtime: Some(runtime),
    };
    Ok((running, ui))
}
