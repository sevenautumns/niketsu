use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use niketsu::cli::Args;
use niketsu_communicator::P2PCommunicator;
use niketsu_core::builder::CoreBuilder;
use niketsu_core::chunk::ChunkRoute;
use niketsu_core::config::Config;
use niketsu_core::file_database::FileDatabase;
use niketsu_core::logging::setup_logger;
use niketsu_core::playlist::file::PlaylistBrowser;
use niketsu_core::video_provider::VideoProvider;
use niketsu_mpv::Mpv;

#[cfg(all(not(feature = "ratatui"), not(feature = "iced")))]
compile_error!(r#"any ui feature is required ["ratatui", "iced"]"#);

async fn run_app(args: Args) -> Result<()> {
    let chat_logger = setup_logger(args.log_level_terminal.into(), args.log_level_chat.into())?;
    let mut config: Config = Config::load_or_default();

    // for this run only: the setting in the file stays what it is
    config.join_this_run = args.auto_connect;

    let fetch = ChunkRoute::default();
    let provide = ChunkRoute::default();
    let player = Mpv::new(fetch.clone()).context("mpv could not be started")?;
    let communicator = P2PCommunicator::new(fetch, provide.clone());
    let video_provider = VideoProvider::new(provide);
    let mut file_database = FileDatabase::default();
    if !args.skip_database_refresh {
        file_database = FileDatabase::new(config.media_dirs.iter().map(PathBuf::from).collect());
    }

    let (core, ui) = CoreBuilder::builder()
        .player(Box::new(player))
        .communicator(Box::new(communicator))
        .file_database(Box::new(file_database))
        .video_provider(Box::new(video_provider))
        .chat_logger(chat_logger)
        .config(config)
        .saved_playlist(PlaylistBrowser::latest_for_room)
        .save_playlist(PlaylistBrowser::save)
        .save_config(Config::save)
        .build();

    tokio::task::spawn(core.run());
    match args.ui {
        #[cfg(feature = "iced")]
        niketsu::cli::UI::Iced => niketsu_iced::IcedUI::start(ui).await,
        #[cfg(feature = "ratatui")]
        niketsu::cli::UI::Ratatui => niketsu_ratatui::RatatuiUI::start(ui).await,
    }
}

fn main() -> Result<()> {
    let args = Args::parse();

    // Iced uses winit which owns the main thread and drives the Cocoa loop itself.
    // On macOS, mpv also needs a running Cocoa event loop to destroy its window cleanly.
    // When iced exits, the Cocoa loop is gone, so mpv_terminate_destroy deadlocks. We
    // avoid this by exiting the process immediately after iced closes, mirroring the
    // ratatui path below.
    #[cfg(feature = "iced")]
    if matches!(args.ui, niketsu::cli::UI::Iced) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        if let Err(e) = rt.block_on(run_app(args)) {
            eprintln!("Error: {e:?}");
            std::process::exit(1);
        }
        std::process::exit(0);
    }

    // Ratatui is a terminal UI and never touches Cocoa. On macOS, mpv needs NSApplication
    // running on the main thread to display its video window. We run the app logic on a
    // background thread and occupy the main thread with the Cocoa event loop.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    std::thread::spawn(move || {
        if let Err(e) = rt.block_on(run_app(args)) {
            eprintln!("Error: {e:?}");
            std::process::exit(1);
        }
        std::process::exit(0);
    });

    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        use objc2_foundation::MainThreadMarker;

        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
            // Blocks the main thread; mpv uses this loop to drive its video window.
            app.run()
        }
    }

    #[cfg(not(target_os = "macos"))]
    loop {
        std::thread::park();
    }

    #[cfg(target_os = "macos")]
    Ok(())
}
