#![warn(clippy::unwrap_used)]
#![warn(clippy::too_many_lines)]

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use cli::{Args, UI};
use niketsu::Niketsu;
use niketsu::config::Config;
use niketsu::file_database::FileDatabase;
use niketsu::logging::setup_logger;
use niketsu::playlist::file::PlaylistBrowser;
use niketsu_mpv::Mpv;

mod cli;

#[cfg(all(not(feature = "ratatui"), not(feature = "iced")))]
compile_error!(r#"any ui feature is required ["ratatui", "iced"]"#);

async fn run_app(args: Args) -> Result<()> {
    let chat_logger = setup_logger(args.log_level_terminal.into(), args.log_level_chat.into())?;
    let mut config: Config = Config::load_or_default();

    // for this run only: the setting in the file stays what it is
    config.join_this_run = args.auto_connect;

    let mut file_database = FileDatabase::default();
    if !args.skip_database_refresh {
        file_database = FileDatabase::new(config.media_dirs.iter().map(PathBuf::from).collect());
    }

    let (ui, run) = Niketsu::builder()
        .player(Box::new(|fetch| {
            let mpv = Mpv::new(fetch).context("mpv could not be started")?;
            Ok(Box::new(mpv))
        }))
        .file_database(Box::new(file_database))
        .chat_logger(chat_logger)
        .config(config)
        .saved_playlist(PlaylistBrowser::latest_for_room)
        .save_playlist(PlaylistBrowser::save)
        .save_config(Config::save)
        .build()?;

    tokio::task::spawn(run);
    match args.ui {
        #[cfg(feature = "iced")]
        UI::Iced => niketsu_iced::IcedUI::start(ui).await,
        #[cfg(feature = "ratatui")]
        UI::Ratatui => niketsu_ratatui::RatatuiUI::start(ui).await,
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
    if matches!(args.ui, UI::Iced) {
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
