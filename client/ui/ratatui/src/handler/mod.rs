use enum_dispatch::enum_dispatch;
use playlist::search::PlaylistSearch;
use playlist::video_overlay::VideoName;
use playlist_browser::PlaylistBrowserOverlay;
use ratatui::Frame;
use settings::Settings;

use self::command::Command;
use self::help::Help;
use self::login::Login;
use self::media::MediaDir;
use self::options::Options;
use self::search::BrowserSearch;
use crate::keymap::Context;
use crate::view::App;

pub(crate) mod command;
pub(crate) mod help;
pub(crate) mod login;
pub(crate) mod media;
pub(crate) mod options;
pub(crate) mod playlist;
pub(crate) mod playlist_browser;
pub(crate) mod search;
pub(crate) mod settings;

#[enum_dispatch]
pub trait RenderHandler {
    fn render(&self, frame: &mut Frame, app: &mut App);
}

/// A pane of the main screen that takes the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Chat,
    ChatInput,
    Users,
    Playlist,
    Recently,
}

impl State {
    /// The pane the focus moves on to: round the screen through every
    /// pane, the field a message is written in after the chat it is for.
    pub fn next(self) -> State {
        match self {
            State::Users => State::Recently,
            State::Recently => State::Playlist,
            State::Playlist => State::Chat,
            State::Chat => State::ChatInput,
            State::ChatInput => State::Users,
        }
    }

    /// The pane the focus moves back to: the way of [`next`](Self::next),
    /// the other way round.
    pub fn previous(self) -> State {
        match self {
            State::Users => State::ChatInput,
            State::ChatInput => State::Chat,
            State::Chat => State::Playlist,
            State::Playlist => State::Recently,
            State::Recently => State::Users,
        }
    }

    pub fn above(self) -> Option<State> {
        match self {
            State::Chat => Some(State::Users),
            State::ChatInput => Some(State::Chat),
            State::Playlist => Some(State::Recently),
            State::Users | State::Recently => None,
        }
    }

    pub fn below(self) -> Option<State> {
        match self {
            State::Users => Some(State::Chat),
            State::Chat => Some(State::ChatInput),
            State::Recently => Some(State::Playlist),
            State::ChatInput | State::Playlist => None,
        }
    }

    pub fn left(self) -> Option<State> {
        match self {
            State::Recently => Some(State::Users),
            State::Playlist => Some(State::Chat),
            State::Users | State::Chat | State::ChatInput => None,
        }
    }

    pub fn right(self) -> Option<State> {
        match self {
            State::Users => Some(State::Recently),
            State::Chat | State::ChatInput => Some(State::Playlist),
            State::Recently | State::Playlist => None,
        }
    }

    /// Where the user is once they have entered the pane.
    pub fn context(self) -> Context {
        match self {
            State::Chat => Context::Chat,
            State::ChatInput => Context::ChatInput,
            State::Users => Context::Users,
            State::Playlist => Context::Playlist,
            State::Recently => Context::Recently,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANES: [State; 5] = [
        State::Users,
        State::Recently,
        State::Playlist,
        State::Chat,
        State::ChatInput,
    ];

    #[test]
    fn the_focus_goes_round_through_every_pane_and_back_the_same_way() {
        for start in PANES {
            let mut seen = vec![start];
            let mut pane = start.next();
            while pane != start {
                assert!(!seen.contains(&pane), "{pane:?} twice from {start:?}");
                seen.push(pane);
                pane = pane.next();
            }
            assert_eq!(seen.len(), PANES.len(), "from {start:?}");
            assert_eq!(start.next().previous(), start);
            assert_eq!(start.previous().next(), start);
        }
    }

    #[test]
    fn the_message_field_comes_after_the_chat() {
        assert_eq!(State::Chat.next(), State::ChatInput);
    }
}

#[enum_dispatch(RenderHandler)]
#[derive(Debug, Clone)]
pub enum OverlayState {
    Login(Login),
    Settings(Settings),
    BrowserSearch(BrowserSearch),
    PlaylistSearch(PlaylistSearch),
    Option(Options),
    MediaDir(MediaDir),
    PlaylistBrowser(PlaylistBrowserOverlay),
    VideoName(VideoName),
    Help(Help),
    Command(Command),
}

impl OverlayState {
    /// Where the user is while the overlay is open. The settings say it for
    /// themselves: it depends on the field.
    pub fn context(&self) -> Context {
        match self {
            OverlayState::Login(_) => Context::JoinRoom,
            OverlayState::Settings(_) => Context::Settings,
            OverlayState::BrowserSearch(_) => Context::SearchLibrary,
            OverlayState::PlaylistSearch(_) => Context::SearchPlaylist,
            OverlayState::Option(_) => Context::Menu,
            OverlayState::MediaDir(_) => Context::LibraryFolders,
            OverlayState::PlaylistBrowser(_) => Context::SavedPlaylists,
            OverlayState::VideoName(_) => Context::VideoName,
            OverlayState::Help(_) => Context::Help,
            OverlayState::Command(_) => Context::CommandLine,
        }
    }
}
