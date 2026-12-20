//! What an app needs of mpv when it has no window of its own: a place for
//! the picture, and the controls for its user. What the user does here
//! reaches the room as it does from mpv's own window: the player sees its
//! state change without having asked for it.

use std::ffi::{CStr, CString, c_int, c_void};
use std::sync::{Arc, PoisonError, Weak};
use std::time::Duration;

use tracing::warn;

use crate::Instance;
use crate::bindings::*;

/// How an mpv starts that waits for a screen.
#[cfg(not(target_os = "android"))]
pub(crate) const OPTIONS: &[(&CStr, &CStr)] = &[(c"vo", c"null")];
/// Android's decoders are asked for by name: mpv tries none unasked.
#[cfg(target_os = "android")]
pub(crate) const OPTIONS: &[(&CStr, &CStr)] = &[
    (c"vo", c"null"),
    (c"gpu-context", c"android"),
    (c"opengl-es", c"yes"),
    (c"hwdec", c"mediacodec,mediacodec-copy"),
    (c"ao", c"audiotrack,opensles"),
    // no Android has the yt-dlp this starts, and starting it goes wrong: mpv
    // does it in the memory of the app, and takes the signals from the Java
    // VM there (mpv 0.42, `clone` in osdep/subprocess-posix.c)
    (c"ytdl", c"no"),
];

/// Shows and controls the mpv of a player. Every call does nothing once the
/// player is gone.
#[derive(Debug, Clone)]
pub struct Screen(Weak<Instance>);

/// What the player plays and how far it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub position: Duration,
    /// Nothing where mpv does not know it.
    pub length: Option<Duration>,
    pub paused: bool,
    pub speed: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

/// A track of the video to choose among the others of its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub kind: TrackKind,
    /// Tells it from the others of its kind.
    pub id: i64,
    pub title: Option<String>,
    /// As the file says it: `en`, `eng`, `pt-BR`.
    pub language: Option<String>,
    pub chosen: bool,
}

impl Screen {
    pub(crate) fn new(instance: &Arc<Instance>) -> Self {
        Self(Arc::downgrade(instance))
    }

    /// Draws into `window`, which is what mpv's option `wid` takes on the
    /// platform: on Android the pointer of a global reference to a
    /// `Surface`. It has to last until [`Screen::hide`] returns.
    pub fn show(&self, window: i64) {
        self.with(|mpv| {
            mpv.set(c"wid", &window.to_string());
            mpv.draw_with(c"gpu");
        });
    }

    /// The window has another size now. Only Android does not say so itself.
    pub fn resized(&self, width: u32, height: u32) {
        self.with(|mpv| mpv.set(c"android-surface-size", &format!("{width}x{height}")));
    }

    /// Lets go of the window. The player goes on without a picture.
    pub fn hide(&self) {
        self.with(|mpv| {
            mpv.draw_with(c"null");
            mpv.set(c"wid", "-1");
        });
    }

    /// The user starts playback.
    pub fn play(&self) {
        self.with(|mpv| mpv.pause(false));
    }

    /// The user pauses.
    pub fn pause(&self) {
        self.with(|mpv| mpv.pause(true));
    }

    /// The user goes to `position`.
    pub fn seek(&self, position: Duration) {
        self.with(|mpv| mpv.seek(position));
    }

    /// The user plays at `speed` from now on.
    pub fn set_speed(&self, speed: f64) {
        self.with(|mpv| mpv.play_at(speed));
    }

    /// Nothing while nothing is loaded.
    pub fn playing(&self) -> Option<Playing> {
        self.0.upgrade()?.playing()
    }

    /// The audio and subtitle tracks, in the order of the file.
    pub fn tracks(&self) -> Vec<Track> {
        let instance = self.0.upgrade();
        instance.map(|mpv| mpv.tracks()).unwrap_or_default()
    }

    /// Chooses the track `id` of its kind, or none. It is this user's alone:
    /// the room does not hear of it.
    pub fn choose(&self, kind: TrackKind, id: Option<i64>) {
        let name = match kind {
            TrackKind::Audio => c"aid",
            TrackKind::Subtitle => c"sid",
        };
        let id = id.map_or("no".to_string(), |id| id.to_string());
        self.with(|mpv| {
            mpv.stay();
            mpv.set(name, &id);
        });
    }

    fn with(&self, call: impl FnOnce(&Instance)) {
        if let Some(instance) = self.0.upgrade() {
            call(&instance);
        }
    }
}

impl Instance {
    /// Where the player is stays where it is, whatever seek follows.
    fn stay(&self) {
        let at = self.seconds(c"playback-time");
        *self.unmoved.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    pub(crate) fn take_unmoved(&self) -> Option<Duration> {
        let mut unmoved = self.unmoved.lock().unwrap_or_else(PoisonError::into_inner);
        unmoved.take()
    }

    /// Draws the picture with `output` from now on. mpv has let go of the
    /// one before when this returns.
    pub(crate) fn draw_with(&self, output: &CStr) {
        self.stay();
        self.set(c"vo", &output.to_string_lossy());
    }

    fn pause(&self, pause: bool) {
        let mut flag = c_int::from(pause);
        self.ask(c"pause", mpv_format::MPV_FORMAT_FLAG, &mut flag);
    }

    fn play_at(&self, mut speed: f64) {
        self.ask(c"speed", mpv_format::MPV_FORMAT_DOUBLE, &mut speed);
    }

    /// Sets a property to `value`, which is what `format` says. Does not
    /// wait for mpv, as little as the seek: the calls come from the thread
    /// that draws the app.
    fn ask<T>(&self, name: &CStr, format: mpv_format, value: &mut T) {
        let value = std::ptr::from_mut(value).cast::<c_void>();
        let ret = unsafe { mpv_set_property_async(self.handle.0, 0, name.as_ptr(), format, value) };
        refused(name, ret);
    }

    fn seek(&self, to: Duration) {
        let to = CString::new(to.as_secs_f64().to_string()).expect("a number has no nul");
        let mut command = [
            c"seek".as_ptr(),
            to.as_ptr(),
            c"absolute+exact".as_ptr(),
            std::ptr::null(),
        ];
        let ret = unsafe { mpv_command_async(self.handle.0, 0, command.as_mut_ptr()) };
        refused(c"seek", ret);
    }

    fn playing(&self) -> Option<Playing> {
        Some(Playing {
            position: self.seconds(c"playback-time")?,
            length: self.seconds(c"duration"),
            paused: self.text(c"pause")? == "yes",
            speed: self.text(c"speed")?.parse().ok()?,
        })
    }

    fn tracks(&self) -> Vec<Track> {
        let count = self.text(c"track-list/count");
        let count: usize = count.and_then(|count| count.parse().ok()).unwrap_or(0);
        (0..count).filter_map(|at| self.track(at)).collect()
    }

    fn track(&self, at: usize) -> Option<Track> {
        let part = |part: &str| {
            let name = CString::new(format!("track-list/{at}/{part}")).expect("no nul");
            self.text(&name)
        };
        Some(Track {
            kind: match part("type")?.as_str() {
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Subtitle,
                _ => return None,
            },
            id: part("id")?.parse().ok()?,
            title: part("title"),
            language: part("lang"),
            chosen: part("selected")? == "yes",
        })
    }

    fn seconds(&self, name: &CStr) -> Option<Duration> {
        let seconds = self.text(name)?.parse().ok()?;
        Duration::try_from_secs_f64(seconds).ok()
    }

    /// A property as mpv writes it, if it has one now.
    fn text(&self, name: &CStr) -> Option<String> {
        unsafe {
            let value = mpv_get_property_string(self.handle.0, name.as_ptr());
            if value.is_null() {
                return None;
            }
            let text = CStr::from_ptr(value).to_string_lossy().into_owned();
            mpv_free(value as *mut c_void);
            Some(text)
        }
    }

    fn set(&self, name: &CStr, value: &str) {
        let value = CString::new(value).expect("no nul");
        let ret = unsafe { mpv_set_property_string(self.handle.0, name.as_ptr(), value.as_ptr()) };
        refused(name, ret);
    }
}

fn refused(what: &CStr, ret: c_int) {
    if ret < 0 {
        let error = mpv_error::try_from(ret).map_or(ret.to_string(), |error| error.to_string());
        warn!(?what, %error, "mpv refused what the app asked for");
    }
}
