//! What happens in the window, as messages, and what each one does.
//!
//! Something a user does that core has a word for is an [`Action`], and is
//! performed in [`ViewModel::perform`](crate::perform). The other messages
//! carry what an action cannot: what was typed, which row was clicked, where
//! a video was dropped, what a search found.

use std::time::Duration;

use enum_dispatch::enum_dispatch;
use iced::Task;
use iced::widget::{Id, pane_grid};
use niketsu_core::ui::{Action, UiState};
use tracing::debug;

use crate::perform::Place;
use crate::shortcuts::{self, Key};
use crate::view::ViewModel;
use crate::widget::browse::FolderPicked;
use crate::widget::chat::message::{MessageInput, ScrollMessages};
use crate::widget::help::{HelpFilter, HelpSection};
use crate::widget::operation::typing;
use crate::widget::playlist::message::{
    AddVideo, AutoScroll, Dragged, Interaction, OpenContext, Press, Release,
};
use crate::widget::search::message::{
    Click, Query, SavedPlaylistsRead, SearchFinished, TimespanChange,
};
use crate::widget::settings::FOLDER;
use crate::widget::settings::message::{
    FolderInput, FoldersFound, PasswordInput, PickFolder, PortInput, RelayInput, RemoveFolder,
    RoomInput, ThemeChange, UsernameInput,
};

/// How long the split between the panes has to rest before it counts as
/// set and is written down.
const SPLIT_SETTLES: Duration = Duration::from_millis(500);

/// The one way a message is handled: it changes what the window shows, and
/// may ask for more to be done.
#[enum_dispatch]
pub trait MessageHandler {
    fn handle(self, model: &mut ViewModel) -> Task<Message>;
}

#[enum_dispatch(MessageHandler)]
#[derive(Debug, Clone)]
pub enum Message {
    Perform(Action),
    StateChanged,
    CoreStopped,
    KeyPress,
    ShiftHeld,
    PaneResized,
    SplitSettled,
    // the settings
    UsernameInput,
    RoomInput,
    PasswordInput,
    RelayInput,
    PortInput,
    FolderInput,
    FoldersFound,
    PickFolder,
    FolderPicked,
    RemoveFolder,
    ThemeChange,
    // the playlist
    Press,
    Release,
    Interaction,
    Dragged,
    AutoScroll,
    OpenContext,
    AddVideo,
    // the chat
    ScrollMessages,
    MessageInput,
    // the help
    HelpSection,
    HelpFilter,
    // the searches of the library, of the playlist and of the saved
    // playlists, and the recently added videos
    Query,
    TimespanChange,
    Click,
    SearchFinished,
    SavedPlaylistsRead,
}

impl MessageHandler for Action {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.perform(self).unwrap_or_else(|unsupported| {
            debug!(action = ?self, ?unsupported, "action asked for");
            Task::none()
        })
    }
}

/// Core shows something else now.
#[derive(Debug, Clone)]
pub struct StateChanged(pub UiState);

impl MessageHandler for StateChanged {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let follow = model.follow_core(self.0);
        // Keep the chat pinned to the bottom when new messages arrive.
        Task::batch([follow, model.chat_widget_state.snap()])
    }
}

/// Core has stopped, so there is nothing to show any more.
#[derive(Debug, Clone, Copy)]
pub struct CoreStopped;

impl MessageHandler for CoreStopped {
    fn handle(self, _: &mut ViewModel) -> Task<Message> {
        iced::exit()
    }
}

/// The split between the chat pane and the side pane was dragged.
#[derive(Debug, Clone)]
pub struct PaneResized(pub pane_grid::ResizeEvent);

impl MessageHandler for PaneResized {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let ratio = self.0.ratio;
        model.panes.resize(self.0.split, ratio);
        model.iced_config.pane_ratio = ratio;
        // a drag is many of these: the split is written once it rests
        let settled = async move {
            tokio::time::sleep(SPLIT_SETTLES).await;
            ratio
        };
        Task::perform(settled, |ratio| SplitSettled(ratio).into())
    }
}

/// The split has been at this ratio for a while.
#[derive(Debug, Clone, Copy)]
pub struct SplitSettled(pub f32);

impl MessageHandler for SplitSettled {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        // dragged on since: the message of the later ratio writes it
        if model.iced_config.pane_ratio == self.0 {
            model.save_own();
        }
        Task::none()
    }
}

/// A key of the table of [`shortcuts`] was pressed. `captured` says that a
/// widget has taken the press already: a field that has the keyboard.
#[derive(Debug, Clone, Copy)]
pub struct KeyPress {
    pub key: Key,
    pub captured: bool,
}

impl KeyPress {
    /// The action the key triggers where the user is, as the table of
    /// [`shortcuts`] binds it. iced binds few keys: every action has a
    /// control, and a key is extra.
    fn action(self, place: Place, offers: impl Fn(Action) -> bool) -> Option<Action> {
        match (place, self.key) {
            // the menu of a video is the window's own and no part of the
            // help, so no row says how it is left
            (Place::VideoMenu, Key::ESC) => Some(Action::Back),
            // a key a field took is text, or Enter in that field, which
            // the field sends itself; Esc leaves a place from its fields
            // as well
            (_, key) if self.captured && key != Key::ESC => None,
            (_, key) => shortcuts::lookup(place, key, offers),
        }
    }

    /// Whether the key acts on the playlist, which it does only while no
    /// field has the keyboard. A field leaves Up and Down, and Z held with
    /// Ctrl, alone, so they do not arrive as `captured`, and the window has
    /// to ask. In a search the field has the keyboard on purpose: there the
    /// keys move in what it found.
    fn acts_on_playlist(self, place: Place) -> bool {
        let keys = matches!(
            self.key,
            Key::UP | Key::DOWN | Key::SHIFT_DOWN | Key::UNDO | Key::REDO
        );
        place == Place::Window && keys
    }
}

impl MessageHandler for KeyPress {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let place = model.place();
        match self.action(place, |action| model.offers(action)) {
            Some(action) if self.acts_on_playlist(place) => {
                typing().then(move |typing| match typing {
                    true => Task::none(),
                    false => Task::done(action.into()),
                })
            }
            // Tab fills in a folder only in the field of the folders
            Some(Action::Complete) => {
                let focused = iced::widget::operation::is_focused(Id::new(FOLDER));
                focused.then(|focused| match focused {
                    true => Task::done(Action::Complete.into()),
                    false => Task::none(),
                })
            }
            Some(action) => action.handle(model),
            None => Task::none(),
        }
    }
}

/// Shift was pressed or let go of. While it is held, a click on a row of
/// a list selects the rows from the picked one to it: a click cannot say
/// which keys are held, so the window keeps it.
#[derive(Debug, Clone, Copy)]
pub struct ShiftHeld(pub bool);

impl MessageHandler for ShiftHeld {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.selects_several = self.0;
        Task::none()
    }
}
