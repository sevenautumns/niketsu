use clap::{Parser, ValueEnum};
use strum::Display;
use tracing::Level;

#[derive(Parser, Debug)]
#[command(name = "niketsu", author, version, about, long_about = None)]
pub struct Args {
    /// Run in a window (iced) or in the terminal (ratatui)
    #[arg(value_enum, short, long, default_value_t = UI::default())]
    pub ui: UI,
    /// Do not scan the library folders on start
    #[arg(short, long)]
    pub skip_database_refresh: bool,
    /// Join the last room on start, or do not, whatever the settings say
    #[arg(short, long)]
    pub auto_connect: Option<bool>,
    /// How much of the log is written to the terminal (not with ratatui)
    #[arg(short = 't', long, default_value_t = LogLevel::default())]
    pub log_level_terminal: LogLevel,
    /// How much of the log is shown in the chat
    #[arg(short = 'c', long, default_value_t = LogLevel::default())]
    pub log_level_chat: LogLevel,
}

#[derive(ValueEnum, Debug, Default, Display, Clone, Copy, PartialEq)]
#[strum(serialize_all = "snake_case")]
pub enum UI {
    #[cfg(feature = "iced")]
    #[cfg_attr(feature = "iced", default)]
    Iced,
    #[cfg(feature = "ratatui")]
    #[cfg_attr(all(feature = "ratatui", not(feature = "iced")), default)]
    Ratatui,
}

#[derive(ValueEnum, Debug, Default, Display, Clone, Copy, PartialEq)]
#[strum(serialize_all = "snake_case")]
pub enum LogLevel {
    #[default]
    Off,
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl From<LogLevel> for Option<Level> {
    fn from(value: LogLevel) -> Self {
        match value {
            LogLevel::Off => None,
            LogLevel::Error => Some(Level::ERROR),
            LogLevel::Warn => Some(Level::WARN),
            LogLevel::Info => Some(Level::INFO),
            LogLevel::Debug => Some(Level::DEBUG),
            LogLevel::Trace => Some(Level::TRACE),
        }
    }
}
