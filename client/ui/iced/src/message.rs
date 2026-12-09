//! What happens in the window, as messages, and what each one does.
//!
//! Something a user does that core has a word for is an [`Action`], and is
//! performed in [`ViewModel::perform`](crate::perform). The other messages
//! carry what an action cannot: what was typed, which row was clicked, where
//! a video was dropped, what a search found.

use std::time::Duration;

use enum_dispatch::enum_dispatch;
use iced::Task;
use iced::keyboard::key::Named;
use iced::widget::pane_grid;
use niketsu_core::ui::Action;
use tracing::debug;

use crate::perform::Place;
use crate::view::ViewModel;
use crate::widget::chat::message::{MessageInput, ScrollMessages};
use crate::widget::file_search::message::{Click, Query, SearchFinished};
use crate::widget::playlist::message::{
    AddVideo, AutoScroll, Dragged, Interaction, OpenContext, Press, Release,
};
use crate::widget::settings::message::{
    FolderInput, PasswordInput, PortInput, RelayInput, RemoveFolder, RoomInput, ThemeChange,
    UsernameInput,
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
    ModelChanged,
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
    // the search of the library
    Query,
    Click,
    SearchFinished,
}

impl MessageHandler for Action {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.perform(self).unwrap_or_else(|unsupported| {
            debug!(action = ?self, ?unsupported, "action asked for");
            Task::none()
        })
    }
}

/// Core has published something.
#[derive(Debug, Clone, Copy)]
pub struct ModelChanged;

impl MessageHandler for ModelChanged {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.update_from_inner_model();
        if !model.model.running.get_inner() {
            return iced::exit();
        }
        // Keep the chat pinned to the bottom when new messages arrive.
        model.chat_widget_state.snap()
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

/// A named key press observed by the runtime, along with whether Shift
/// was held and whether some widget already captured it (e.g. a focused
/// text input).
#[derive(Debug, Clone, Copy)]
pub struct KeyPress {
    pub key: Named,
    pub shift: bool,
    pub captured: bool,
}

impl KeyPress {
    /// The action the key triggers where the user is. iced binds few keys:
    /// every action has a control, and a key is extra.
    fn action(self, place: Place) -> Option<Action> {
        match (place, self.key) {
            (_, Named::Escape) => Some(Action::Back),
            (Place::Search, Named::ArrowUp) => Some(Action::MoveUp),
            (Place::Search, Named::ArrowDown) if self.shift => Some(Action::ExtendSelection),
            (Place::Search, Named::ArrowDown) => Some(Action::MoveDown),
            (Place::Window, Named::ArrowDown) if self.shift && !self.captured => {
                Some(Action::ExtendSelection)
            }
            // in the field of the search Enter is its own submit already
            (Place::Search, Named::Enter) if !self.captured => Some(Action::AddToPlaylist),
            (Place::Window, Named::Space) if !self.captured => Some(Action::SetReady),
            _ => None,
        }
    }
}

impl MessageHandler for KeyPress {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        match self.action(model.place()) {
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
