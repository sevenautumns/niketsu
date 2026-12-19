//! The face of a page in a browser, through wasm-bindgen. A page is handed
//! what an app is handed, the state, the words and what it may ask for,
//! with the records as JSON by the names the screens give them (`json`).

#[cfg(not(uniffi))]
use niketsu::ui::Action;

mod json;
#[cfg(target_arch = "wasm32")]
mod page;

/// What a page cannot do: share a video, or stream one from a user, as a
/// page serves no bytes and has no player that reads them; and read its
/// folders again, as it is handed what its user picked.
#[cfg(not(uniffi))]
pub(crate) const CANNOT: &[Action] = &[
    Action::ShareVideo,
    Action::StopSharing,
    Action::StreamFromUser,
    Action::RescanLibrary,
    Action::StopScan,
    Action::SetKeepSharing,
];
