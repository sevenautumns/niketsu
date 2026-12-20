use std::ops::Deref;
use std::sync::Arc;

use arcstr::ArcStr;
use chrono::{DateTime, Local};
use tracing::Level;

#[derive(Clone, PartialEq, Eq)]
pub struct PlayerMessage {
    inner: Arc<PlayerMessageInner>,
}

impl std::fmt::Debug for PlayerMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl Deref for PlayerMessage {
    type Target = PlayerMessageInner;

    fn deref(&self) -> &Self::Target {
        self.inner.deref()
    }
}

impl PlayerMessage {
    /// A line for the chat, stamped with the time it is made.
    pub fn new(message: impl Into<String>, source: MessageSource, level: MessageLevel) -> Self {
        PlayerMessageInner {
            message: message.into(),
            source,
            level,
            timestamp: Local::now(),
        }
        .into()
    }

    /// Why this program cannot do what its user asked for.
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(message, MessageSource::Internal, MessageLevel::Error)
    }
}

impl From<PlayerMessageInner> for PlayerMessage {
    fn from(value: PlayerMessageInner) -> Self {
        let inner = Arc::new(value);
        Self { inner }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PlayerMessageInner {
    pub message: String,
    pub source: MessageSource,
    pub level: MessageLevel,
    pub timestamp: DateTime<Local>,
}

impl std::fmt::Debug for PlayerMessageInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerMessage")
            .field("message", &self.message)
            .field("source", &self.source)
            .field("level", &self.level)
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageSource {
    UserMessage(ArcStr),
    UserAction(ArcStr),
    /// What a user did to the playback.
    Playback(ArcStr),
    /// What the room tells this user, in no user's name.
    Room,
    /// What this program tells its user.
    Internal,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MessageLevel {
    Normal,
    Success,
    Warn,
    Error,
    Debug,
    Trace,
}

impl From<Level> for MessageLevel {
    fn from(value: Level) -> Self {
        match value {
            Level::ERROR => MessageLevel::Error,
            Level::WARN => MessageLevel::Warn,
            Level::INFO => MessageLevel::Success,
            Level::DEBUG => MessageLevel::Debug,
            Level::TRACE => MessageLevel::Trace,
        }
    }
}
