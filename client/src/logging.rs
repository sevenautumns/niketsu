//! Where the log goes: a file, and as much as is asked for into the terminal
//! and the chat.

use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::Result;
use niketsu::logging::{ChatLogger, ChatLoggerSender};
use tracing::Level;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

static FILE_GUARD: OnceLock<WorkerGuard> = OnceLock::new();

/// Logs into a file in `folder`.
pub fn setup_logger(
    folder: &Path,
    term_filter: Option<Level>,
    chat_filter: Option<Level>,
) -> Result<ChatLogger> {
    let (logger, chat_logger) = ChatLoggerSender::new();
    let terminal_filter = Targets::new().with_target("niketsu", term_filter);
    let terminal = tracing_subscriber::fmt::Layer::default().with_filter(terminal_filter);
    let tracer = tracing_subscriber::registry().with(terminal);

    let chat_filter = Targets::new().with_target("niketsu", chat_filter);
    let chat = logger.with_filter(chat_filter);
    let tracer = tracer.with(chat);

    std::fs::create_dir_all(folder)?;
    let appender = File::create(folder.join("niketsu.log"))?;
    let (non_blocking_appender, guard) = tracing_appender::non_blocking(appender);
    FILE_GUARD.set(guard).ok();
    let file_filter = Targets::new().with_target("niketsu", Level::TRACE);
    let file = tracing_subscriber::fmt::Layer::default()
        .with_ansi(false)
        .with_file(true)
        .with_line_number(true)
        .with_writer(non_blocking_appender)
        .with_filter(file_filter);
    tracer.with(file).init();

    Ok(chat_logger)
}
