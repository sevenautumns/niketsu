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

    /// Why this program cannot do what its user asked for, or what went
    /// wrong.
    pub fn error(problem: Problem) -> Self {
        Self::new(
            problem.sentence(),
            MessageSource::Internal,
            MessageLevel::Error,
        )
    }
}

/// Whether `text` ends as an error does: it is a sentence, and ends in a
/// full stop. A status, and what a user did, are statements without one
/// (`client/ui/DESIGN.md` §8).
pub fn ends_as_an_error(text: &str) -> bool {
    text.ends_with('.')
}

/// What went wrong, or cannot be done, that this program tells its user in
/// the chat. Each is said as a sentence ([`ends_as_an_error`]), which a test
/// holds every one of them to.
#[derive(Debug, Clone, PartialEq, Eq, strum::EnumIter)]
pub enum Problem {
    /// Sharing was asked for while no video plays.
    NothingToShare,
    /// Sharing was asked for a video this user has no file of.
    NotInLibraryToShare,
    /// Streaming was asked for while no video plays.
    NothingToStream,
    /// Streaming was asked for a video this user has a file of.
    PlaysFromLibrary,
    /// Streaming was asked for, and nobody shares the video.
    NobodyShares,
    /// The stream of the video from another user stopped.
    StreamFailed,
    /// The player could not play the file or the URL.
    NotPlayable,
    /// The video that was shared could not be read anymore.
    SharingStopped,
    /// The settings could not be written down, for the reason the system
    /// gave.
    SettingsNotSaved(String),
}

impl Problem {
    /// The problem as the chat says it.
    pub fn sentence(&self) -> String {
        match self {
            Problem::NothingToShare => "No video is playing, so there is nothing to share.".into(),
            Problem::NotInLibraryToShare => {
                "This video is not in your library, so you cannot share it.".into()
            }
            Problem::NothingToStream => {
                "No video is playing, so there is nothing to stream.".into()
            }
            Problem::PlaysFromLibrary => {
                "This video is in your library and plays from there.".into()
            }
            Problem::NobodyShares => "Nobody in the room shares this video.".into(),
            Problem::StreamFailed => "The stream of the video failed.".into(),
            Problem::NotPlayable => "The player could not play the video.".into(),
            Problem::SharingStopped => "Stopped sharing: the video could not be read.".into(),
            Problem::SettingsNotSaved(why) => format!("Your settings could not be saved: {why}."),
        }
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

#[cfg(test)]
mod tests {
    use strum::IntoEnumIterator;

    use super::*;

    /// Every problem the chat is told of, as a sentence: with a capital and
    /// a full stop, also where it ends in the reason the system gave.
    #[test]
    fn every_problem_is_said_in_a_sentence() {
        for problem in Problem::iter() {
            let sentence = problem.sentence();
            assert!(sentence.starts_with(char::is_uppercase), "{sentence}");
            assert!(ends_as_an_error(&sentence), "{sentence}");
        }
        let full = Problem::SettingsNotSaved("disk full".to_string()).sentence();
        assert_eq!(full, "Your settings could not be saved: disk full.");
        let line = PlayerMessage::error(Problem::NobodyShares);
        assert_eq!(line.level, MessageLevel::Error);
        assert_eq!(line.message, "Nobody in the room shares this video.");
    }
}
