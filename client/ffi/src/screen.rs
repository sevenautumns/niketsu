//! What an app shows and controls the player with that niketsu brings: mpv.

use std::time::Duration;

/// The picture and the controls of niketsu's own player, which an app draws
/// around. What its user does here reaches the room. Every call does nothing
/// once niketsu is closed.
#[derive(uniffi::Object)]
pub struct Screen(niketsu_mpv::Screen);

impl Screen {
    pub(crate) fn new(screen: niketsu_mpv::Screen) -> Self {
        Self(screen)
    }
}

/// What the player plays and how far it is.
#[derive(uniffi::Record)]
pub struct Playing {
    pub position: Duration,
    /// Nothing while it is not known.
    pub length: Option<Duration>,
    pub paused: bool,
    pub speed: f64,
}

#[derive(uniffi::Enum)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

/// A track of the video to choose among the others of its kind.
#[derive(uniffi::Record)]
pub struct Track {
    pub kind: TrackKind,
    /// Tells it from the others of its kind.
    pub id: i64,
    pub title: Option<String>,
    /// As the file says it: `en`, `eng`, `pt-BR`.
    pub language: Option<String>,
    pub chosen: bool,
}

#[uniffi::export]
impl Screen {
    /// Draws into `window`, which is what mpv's option `wid` takes on the
    /// platform. An Android app has `SurfaceScreen` for it.
    pub fn show(&self, window: i64) {
        self.0.show(window);
    }

    /// The window has another size now.
    pub fn resized(&self, width: u32, height: u32) {
        self.0.resized(width, height);
    }

    /// Lets go of the window, which may be gone once this returns. The
    /// player goes on without a picture.
    pub fn hide(&self) {
        self.0.hide();
    }

    /// The user starts playback.
    pub fn play(&self) {
        self.0.play();
    }

    /// The user pauses.
    pub fn pause(&self) {
        self.0.pause();
    }

    /// The user goes to `position`.
    pub fn seek(&self, position: Duration) {
        self.0.seek(position);
    }

    /// The user plays at `speed`, which the room does then as well.
    pub fn set_speed(&self, speed: f64) {
        self.0.set_speed(speed);
    }

    /// Nothing while nothing is loaded. It changes all the time: an app asks
    /// for it as often as it draws it.
    pub fn playing(&self) -> Option<Playing> {
        self.0.playing().map(Playing::from)
    }

    /// The audio and subtitle tracks, in the order of the file.
    pub fn tracks(&self) -> Vec<Track> {
        self.0.tracks().into_iter().map(Track::from).collect()
    }

    /// Chooses the track `id` of its kind, or none. It is this user's alone:
    /// the room does not hear of it.
    pub fn choose(&self, kind: TrackKind, id: Option<i64>) {
        self.0.choose(kind.into(), id);
    }
}

impl From<niketsu_mpv::Playing> for Playing {
    fn from(playing: niketsu_mpv::Playing) -> Self {
        Self {
            position: playing.position,
            length: playing.length,
            paused: playing.paused,
            speed: playing.speed,
        }
    }
}

impl From<niketsu_mpv::Track> for Track {
    fn from(track: niketsu_mpv::Track) -> Self {
        Self {
            kind: match track.kind {
                niketsu_mpv::TrackKind::Audio => TrackKind::Audio,
                niketsu_mpv::TrackKind::Subtitle => TrackKind::Subtitle,
            },
            id: track.id,
            title: track.title,
            language: track.language,
            chosen: track.chosen,
        }
    }
}

impl From<TrackKind> for niketsu_mpv::TrackKind {
    fn from(kind: TrackKind) -> Self {
        match kind {
            TrackKind::Audio => Self::Audio,
            TrackKind::Subtitle => Self::Subtitle,
        }
    }
}
