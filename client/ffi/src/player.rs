//! The player an app brings.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use niketsu::chunk::FetchRoute;
use niketsu::file_database::Location;
use niketsu::player::{
    MediaPlayerEvent, MediaPlayerTrait, PlayerCachePause, PlayerFailed, PlayerFileEnd,
    PlayerLoaded, PlayerPause, PlayerPositionChange, PlayerSpeedChange, PlayerStart,
    Source as CoreSource,
};
use niketsu::stream::{Cancel, ReadError, Reader};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// A player that follows the room. niketsu tells it what to load and where
/// to be, on a thread of its own and one call after the other; a player that
/// lives on the main thread passes the call on there and answers from what
/// it last knew. No call may throw.
#[cfg_attr(uniffi, uniffi::export(with_foreign))]
pub trait Player: Send + Sync {
    /// Called once, before anything else: where to tell what the player's
    /// user did in it, and what became of a load. What niketsu itself asked
    /// for is not told.
    fn attach(&self, reports: Arc<PlayerReports>);
    fn start(&self);
    fn pause(&self);
    /// Nothing while the player holds nothing.
    fn is_paused(&self) -> Option<bool>;
    fn set_speed(&self, speed: f64);
    fn set_position(&self, position: Duration);
    /// Where the player is. Nothing while it holds nothing, is still loading
    /// or is on its way to another position.
    fn position(&self) -> Option<Duration>;
    /// Loads `source`, paused at `position`, in place of what the player
    /// holds.
    fn load(&self, source: Source, position: Duration);
    fn unload(&self);
}

/// What a player plays a video from.
#[cfg_attr(uniffi, derive(uniffi::Enum))]
#[cfg_attr(
    not(uniffi),
    expect(dead_code, reason = "a page plays no file and no stream")
)]
pub enum Source {
    /// A file, by its path.
    File { path: String },
    /// What the app's library named a file by, or an address in the web.
    Uri { uri: String },
    /// A file another user shares.
    Stream { stream: Arc<Stream> },
}

/// Why a stream gave no bytes.
#[derive(Debug, thiserror::Error)]
#[cfg_attr(uniffi, derive(uniffi::Error))]
pub enum StreamError {
    #[error("the read was cancelled")]
    Cancelled,
    /// The stream is of no use any more: the player says it failed.
    #[error("the stream failed")]
    Failed,
}

/// A file another user shares, read over the network.
#[cfg_attr(uniffi, derive(uniffi::Object))]
#[cfg_attr(not(uniffi), expect(dead_code, reason = "a page streams nothing"))]
pub struct Stream {
    size: u64,
    reader: Mutex<Reader>,
    cancel: Arc<Cancel>,
}

#[cfg_attr(uniffi, uniffi::export)]
#[cfg_attr(not(uniffi), expect(dead_code, reason = "a page streams nothing"))]
impl Stream {
    /// How many bytes the file has.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// At most `length` bytes from `offset`, fewer where the next ones have
    /// to be waited for, none at the end. It blocks until they are there:
    /// not for the main thread.
    pub fn read(&self, offset: u64, length: u32) -> Result<Vec<u8>, StreamError> {
        let mut reader = self.reader.lock().unwrap_or_else(PoisonError::into_inner);
        let left = self.size.saturating_sub(offset);
        let mut bytes = vec![0; u64::from(length).min(left) as usize];
        reader.seek(offset);
        let read = reader.read(&mut bytes).map_err(|error| match error {
            ReadError::Cancelled => StreamError::Cancelled,
            ReadError::Failed => StreamError::Failed,
        })?;
        bytes.truncate(read);
        Ok(bytes)
    }

    /// Ends the read that waits, and every later one: the player is done
    /// with the stream.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

/// Where a player tells what happened in it. What it tells of a video it no
/// longer holds is its own to leave out.
#[cfg_attr(uniffi, derive(uniffi::Object))]
pub struct PlayerReports(UnboundedSender<MediaPlayerEvent>);

impl PlayerReports {
    fn tell(&self, event: impl Into<MediaPlayerEvent>) {
        // niketsu has stopped, and nobody wants to know
        self.0.send(event.into()).ok();
    }
}

#[cfg_attr(uniffi, uniffi::export)]
impl PlayerReports {
    /// The user paused.
    pub fn paused(&self) {
        self.tell(PlayerPause);
    }

    /// The user started playback.
    pub fn started(&self) {
        self.tell(PlayerStart);
    }

    /// The player waits for more to play, and the room is to wait with it.
    #[cfg_attr(not(uniffi), expect(dead_code, reason = "a page does not tell it yet"))]
    pub fn buffering(&self) {
        self.tell(PlayerCachePause);
    }

    /// The user went to `position`.
    pub fn seeked(&self, position: Duration) {
        self.tell(PlayerPositionChange::new(position));
    }

    /// The user changed the speed.
    pub fn speed_changed(&self, speed: f64) {
        self.tell(PlayerSpeedChange::new(speed));
    }

    /// What was to be loaded is, and has a position from now on.
    pub fn loaded(&self) {
        self.tell(PlayerLoaded);
    }

    /// The video played to its end.
    pub fn ended(&self) {
        self.tell(PlayerFileEnd);
    }

    /// The video cannot be played, or not any further.
    pub fn failed(&self) {
        self.tell(PlayerFailed);
    }
}

/// An app's player as core knows one.
pub(crate) struct AppPlayer {
    player: Arc<dyn Player>,
    fetch: FetchRoute,
    events: UnboundedReceiver<MediaPlayerEvent>,
}

impl fmt::Debug for AppPlayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppPlayer").finish_non_exhaustive()
    }
}

impl AppPlayer {
    pub(crate) fn new(player: Arc<dyn Player>, fetch: FetchRoute) -> Self {
        let (reports, events) = unbounded_channel();
        player.attach(Arc::new(PlayerReports(reports)));
        Self {
            player,
            fetch,
            events,
        }
    }

    fn source(&self, source: CoreSource) -> Source {
        match source {
            CoreSource::File(Location::Path(path)) => Source::File {
                path: path.to_string_lossy().into_owned(),
            },
            CoreSource::File(Location::Uri(uri)) => Source::Uri {
                uri: uri.to_string(),
            },
            CoreSource::Url(uri) => Source::Uri { uri },
            CoreSource::Stream { provider, file } => {
                let cancel = Arc::new(Cancel::default());
                let reader = Reader::of(&file, provider, self.fetch.clone(), cancel.clone());
                let stream = Stream {
                    size: file.size,
                    reader: Mutex::new(reader),
                    cancel,
                };
                Source::Stream {
                    stream: Arc::new(stream),
                }
            }
        }
    }
}

#[async_trait]
impl MediaPlayerTrait for AppPlayer {
    fn start(&mut self) {
        self.player.start();
    }

    fn pause(&mut self) {
        self.player.pause();
    }

    fn is_paused(&self) -> Option<bool> {
        self.player.is_paused()
    }

    fn set_speed(&mut self, speed: f64) {
        self.player.set_speed(speed);
    }

    fn set_position(&mut self, pos: Duration) {
        self.player.set_position(pos);
    }

    fn get_position(&mut self) -> Option<Duration> {
        self.player.position()
    }

    fn load(&mut self, source: CoreSource, pos: Duration) {
        self.player.load(self.source(source), pos);
    }

    fn unload(&mut self) {
        self.player.unload();
    }

    async fn event(&mut self) -> MediaPlayerEvent {
        match self.events.recv().await {
            Some(event) => event,
            // the app let go of the reports: nothing comes any more
            None => std::future::pending().await,
        }
    }
}
