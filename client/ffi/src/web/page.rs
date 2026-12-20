//! What a page calls, beside what both faces export: what answers with a
//! record answers with JSON here, and what waits with a promise.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use js_sys::{Function, Promise};
use niketsu::ui::{Listed, Timespan};
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, spawn_local};
use web_sys::HtmlVideoElement;

use super::CANNOT;
use super::film::{Did, Film};
use super::json::Shown;
use super::kept::Kept;
use super::picked::{FolderChange, Library, Picked};
use crate::player::AppPlayer;
use crate::state::State;
use crate::{Niketsu, words};

/// What a running niketsu has in a page.
pub(crate) struct Page {
    film: Film,
    /// The folders picked, in the order they were.
    folders: RefCell<Vec<String>>,
    changes: UnboundedSender<FolderChange>,
}

impl Page {
    /// The library and the folders shown have `folders` now.
    fn change_folders(&self, niketsu: &Niketsu, change: impl FnOnce(&mut Vec<String>)) {
        let mut folders = self.folders.borrow_mut();
        change(&mut folders);
        niketsu.ui.change_folders(folders.clone());
    }
}

/// Where the log goes: the browser's console.
struct Console;

impl std::io::Write for Console {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        let line = String::from_utf8_lossy(line);
        web_sys::console::log_1(&line.trim_end().into());
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[wasm_bindgen]
impl Niketsu {
    /// Starts niketsu on the page's `video`, with the config the browser
    /// kept. A `relay` and a `port` handed in are taken in place of those:
    /// a relay on this machine, in a test.
    pub fn start(
        video: HtmlVideoElement,
        relay: Option<String>,
        port: Option<u16>,
    ) -> Result<Niketsu, JsError> {
        console_error_panic_hook::set_once();
        let log = tracing_subscriber::fmt().without_time().with_ansi(false);
        let log = log
            .with_max_level(tracing::Level::INFO)
            .with_writer(|| Console);
        // a page that started niketsu before has its log already
        log.try_init().ok();
        let mut config = Kept::config();
        config.relay = relay.unwrap_or(config.relay);
        config.port = port.unwrap_or(config.port);
        let film = Film::new(video);
        let played = Arc::new(film.clone());
        let (changes, picked) = unbounded_channel();
        let (ui, run) = niketsu::Niketsu::builder()
            .player(Box::new(move |fetch| {
                Ok(Box::new(AppPlayer::new(played, fetch)))
            }))
            .file_database(Box::new(Library::new(picked)))
            .config(config)
            .storage(Box::new(Kept::default()))
            .cannot(CANNOT)
            .build()
            .map_err(|error| JsError::new(&format!("{error:#}")))?;
        spawn_local(run);
        let page = Page {
            film,
            folders: RefCell::default(),
            changes,
        };
        Ok(Self { page, ui })
    }

    /// Puts the folder called `name` into the library, with its files: what
    /// each is called, the `blob:` address the video plays it from, and when
    /// it was changed, in milliseconds since 1970, in the same order. A
    /// folder of the same name is replaced, and what is no video is left out.
    /// The browser is given back the addresses of a folder that is replaced
    /// or removed.
    pub fn add_folder(
        &self,
        name: String,
        names: Vec<String>,
        addresses: Vec<String>,
        changed: Vec<f64>,
    ) {
        let files = names.into_iter().zip(addresses).zip(changed);
        let files = files.map(|((name, address), changed)| Picked {
            name,
            address,
            changed: UNIX_EPOCH + Duration::try_from_secs_f64(changed / 1000.0).unwrap_or_default(),
        });
        let folder = name.clone();
        let added = FolderChange::Added {
            folder,
            files: files.collect(),
        };
        // niketsu has stopped, and nothing is added any more
        self.page.changes.send(added).ok();
        self.page.change_folders(self, |folders| {
            folders.retain(|folder| *folder != name);
            folders.push(name);
        });
    }

    /// Takes the folder `id` out of the library.
    pub fn remove_folder(&self, id: String) {
        let folder = id.clone();
        self.page
            .changes
            .send(FolderChange::Removed { folder })
            .ok();
        self.page
            .change_folders(self, |folders| folders.retain(|folder| *folder != id));
    }

    /// The user resumed with the controls of the page: the video starts and
    /// the room is told. Nothing while the video holds nothing, as the
    /// three that follow.
    pub fn user_resumes(&self) {
        self.page.film.by_user(Did::Resume);
    }

    pub fn user_pauses(&self) {
        self.page.film.by_user(Did::Pause);
    }

    /// The user went to `seconds` into the video.
    pub fn user_seeks(&self, seconds: f64) {
        let position = Duration::try_from_secs_f64(seconds).unwrap_or_default();
        self.page.film.by_user(Did::Seek(position));
    }

    pub fn user_sets_speed(&self, speed: f64) {
        self.page.film.by_user(Did::Speed(speed));
    }

    /// Calls `shown` with what niketsu shows, as JSON, at once and then after
    /// every change, until niketsu stops.
    pub fn watch(&self, shown: Function) {
        let mut state = self.ui.state.clone();
        state.mark_changed();
        spawn_local(async move {
            while state.changed().await.is_ok() {
                let now = State::new(state.borrow_and_update().clone());
                // what the page did with it is its own
                let _ = shown.call1(&JsValue::NULL, &json(Shown::from(&now)).into());
            }
        });
    }

    /// What niketsu shows now, as JSON.
    pub fn state(&self) -> String {
        let now = State::new(self.ui.state.borrow().clone());
        json(Shown::from(&now))
    }

    /// Adds the video that `text`, what the clipboard holds, names, as
    /// `add_videos` does. Says why not where it names none, as JSON: `null`
    /// where it added it.
    pub fn add_from_clipboard(&self, text: String, after: Option<String>) -> String {
        json(self.add_named(text, after))
    }

    /// The videos of the library that fit `query` best, the best first, as
    /// JSON.
    pub fn search_library(&self, query: String) -> Promise {
        let search = self.library_search(query);
        future_to_promise(async move { Ok(json(search.await).into()) })
    }

    /// The videos of the playlist that fit `query` best, the best first, as
    /// JSON.
    pub fn search_playlist(&self, query: String) -> String {
        json(self.playlist_search(query))
    }

    /// The videos that came into the library within the time span named
    /// `timespan`, the newest first, as JSON.
    pub fn recently_added(&self, timespan: String) -> Result<String, JsError> {
        let timespan: Timespan = serde_json::from_value(Value::String(timespan))?;
        Ok(json(self.added_within(timespan)))
    }

    /// Reads the saved playlists again, and is done once they are read.
    pub fn read_saved_playlists(&self) -> Promise {
        let read = self.saved_playlists_read();
        future_to_promise(async move {
            read.await;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// The saved playlists that fit `query` best, the best first, as they
    /// were when they were last read, as JSON.
    pub fn search_saved_playlists(&self, query: String) -> String {
        json(self.saved_playlists_search(query))
    }
}

/// Every word the screens show that is in no state, as JSON.
#[wasm_bindgen]
pub fn words() -> String {
    super::json::words().to_string()
}

/// What can be done here, as far as it fits what is typed, as JSON: what
/// each is called and what it does.
#[wasm_bindgen]
pub fn help(typed: String) -> String {
    let described = words::help(typed).into_iter().map(|action| {
        let (name, does) = (
            words::action_label(action),
            words::action_description(action),
        );
        serde_json::json!({ "name": name, "does": does })
    });
    json(described.collect::<Vec<_>>())
}

/// What is said at a list of `rows` found videos, as JSON: that there is
/// none, that it is cut off, or `null`.
#[wasm_bindgen]
pub fn found_note(rows: u32) -> String {
    json(words::list_note(Listed::Found, rows))
}

/// The same at the recently added videos.
#[wasm_bindgen]
pub fn recent_note(rows: u32) -> String {
    json(words::list_note(Listed::RecentlyAdded, rows))
}

/// What is said while the port typed is none, as JSON, or `null`.
#[wasm_bindgen]
pub fn port_note(typed: String) -> String {
    json(words::port_note(typed))
}

/// A position of `seconds` in a video the way a person reads it: `12:34`.
#[wasm_bindgen]
pub fn clock(seconds: f64) -> String {
    words::clock(Duration::try_from_secs_f64(seconds).unwrap_or_default())
}

/// What the theme is kept under in the browser's `localStorage`.
#[wasm_bindgen]
pub fn theme_key() -> String {
    super::kept::THEME.to_string()
}

/// `value` as JSON.
fn json(value: impl serde::Serialize) -> String {
    serde_json::to_string(&value).expect("what is shown has text for keys")
}
