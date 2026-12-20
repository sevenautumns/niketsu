//! The page's `<video>` as the player: niketsu moves it, and what the user
//! does with the controls the page draws goes through niketsu as well, which
//! moves the video and tells the room. No event of the element is read to
//! guess who moved it.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use send_wrapper::SendWrapper;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::HtmlVideoElement;

use crate::player::{Player, PlayerReports, Source};

/// What the user did with the controls the page draws.
pub(crate) enum Did {
    Resume,
    Pause,
    Seek(Duration),
    Speed(f64),
}

#[derive(Default)]
struct Held {
    reports: Option<Arc<PlayerReports>>,
    /// Whether the video has something to play.
    loaded: bool,
    /// Where a video that is still loading is to start.
    start: Option<Duration>,
}

/// The browser has one thread, and so has niketsu there: the wrapper only
/// says so.
#[derive(Clone)]
pub(crate) struct Film {
    video: SendWrapper<HtmlVideoElement>,
    held: Arc<Mutex<Held>>,
}

impl Film {
    pub(crate) fn new(video: HtmlVideoElement) -> Self {
        let film = Self {
            video: SendWrapper::new(video),
            held: Arc::default(),
        };
        // what was to be loaded is, and has a position once it is where it
        // was to start
        film.on("loadedmetadata", |film| {
            let start = film.held().start.take().unwrap_or_default();
            film.video.set_current_time(start.as_secs_f64());
        });
        film.on("loadeddata", |film| {
            film.held().loaded = true;
            film.tell(PlayerReports::loaded);
        });
        film.on("ended", |film| film.tell(PlayerReports::ended));
        film.on("error", |film| {
            // letting go of a video is an error of an empty address
            if film.video.has_attribute("src") {
                film.tell(PlayerReports::failed);
            }
        });
        film
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn on(&self, event: &str, then: fn(&Film)) {
        let film = self.clone();
        let then = Closure::<dyn FnMut()>::new(move || then(&film));
        let listens =
            (self.video).add_event_listener_with_callback(event, then.as_ref().unchecked_ref());
        listens.expect("a video takes listeners");
        // for as long as the page
        then.forget();
    }

    fn tell(&self, what: fn(&PlayerReports)) {
        let reports = self.held().reports.clone();
        if let Some(reports) = reports {
            what(&reports);
        }
    }

    fn loaded(&self) -> bool {
        self.held().loaded
    }

    /// The user's own doing: the video does it, and niketsu hears of it.
    /// Nothing while the video holds nothing.
    pub(crate) fn by_user(&self, did: Did) {
        let reports = self.held().reports.clone();
        let Some(reports) = reports.filter(|_| self.loaded()) else {
            return;
        };
        match did {
            Did::Resume => {
                self.start();
                reports.started();
            }
            Did::Pause => {
                self.pause();
                reports.paused();
            }
            Did::Seek(position) => {
                self.video.set_current_time(position.as_secs_f64());
                reports.seeked(position);
            }
            Did::Speed(speed) => {
                self.video.set_playback_rate(speed);
                reports.speed_changed(speed);
            }
        }
    }
}

impl Player for Film {
    fn attach(&self, reports: Arc<PlayerReports>) {
        self.held().reports = Some(reports);
    }

    fn start(&self) {
        // a browser refuses where the user has not touched the page yet,
        // and the room is not told
        let _ = self.video.play();
    }

    fn pause(&self) {
        let _ = self.video.pause();
    }

    fn is_paused(&self) -> Option<bool> {
        self.loaded().then(|| self.video.paused())
    }

    fn set_speed(&self, speed: f64) {
        self.video.set_playback_rate(speed);
    }

    fn set_position(&self, position: Duration) {
        if self.loaded() {
            self.video.set_current_time(position.as_secs_f64());
        }
    }

    fn position(&self) -> Option<Duration> {
        let there = self.loaded() && !self.video.seeking();
        there.then(|| Duration::try_from_secs_f64(self.video.current_time()).unwrap_or_default())
    }

    fn load(&self, source: Source, position: Duration) {
        let address = match source {
            Source::Uri { uri } => uri,
            // a page has no paths, and streams nothing
            Source::File { .. } | Source::Stream { .. } => return self.tell(PlayerReports::failed),
        };
        {
            let mut held = self.held();
            held.loaded = false;
            held.start = Some(position);
        }
        let _ = self.video.pause();
        self.video.set_src(&address);
        self.video.load();
    }

    fn unload(&self) {
        self.held().loaded = false;
        let _ = self.video.remove_attribute("src");
        self.video.load();
    }
}
