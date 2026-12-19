//! What a page calls, beside what both faces export: what answers with a
//! record answers with JSON here, and what waits with a promise.

use std::time::Duration;

use js_sys::{Function, Promise};
use niketsu::ui::{Listed, Timespan};
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, spawn_local};

use super::json::Shown;
use crate::state::State;
use crate::{Niketsu, words};

#[wasm_bindgen]
impl Niketsu {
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

/// `value` as JSON.
fn json(value: impl serde::Serialize) -> String {
    serde_json::to_string(&value).expect("what is shown has text for keys")
}
