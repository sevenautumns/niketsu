//! Everything a user can do, and the words for it.
//!
//! A front end binds an [`Action`] to a key or a control and shows its
//! [`label`](Action::label); it writes no word of its own. The words follow
//! `client/ui/DESIGN.md` §4 and §8.

use serde::Serialize;
use strum::VariantArray;

use crate::fuzzy::FuzzyEntry;

/// Something a user can do. A page is told it by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, VariantArray, Serialize)]
pub enum Action {
    // the room
    JoinRoom,
    SetReady,
    SendMessage,

    // the playing video
    ShareVideo,
    StopSharing,
    StreamFromUser,

    // the playlist
    Play,
    Remove,
    Move,
    AddToPlaylist,
    AddFromClipboard,
    ExtendDown,
    ExtendUp,
    SearchPlaylist,
    GoToPlaying,
    GoToVideo,
    UndoPlaylistChange,
    RedoPlaylistChange,

    // the library
    OpenLibraryFolders,
    AddLibraryFolder,
    BrowseFolders,
    RemoveLibraryFolder,
    RescanLibrary,
    StopScan,
    SearchLibrary,
    ShowRecentlyAdded,
    ChooseTimespan,
    OpenSavedPlaylists,

    // settings
    OpenSettings,
    SetRelay,
    SetPort,
    SetJoinOnStart,
    SetKeepSharing,
    ChooseTheme,
    RestoreDefaults,

    OpenHelp,
    FilterHelp,

    // what only the TUI offers
    OpenMenu,
    OpenCommandLine,
    CopyVideos,
    PasteVideos,
    ReverseSelection,
    CopyName,
    /// Both front ends offer it; it stays here for the order in which the
    /// command line lists its commands.
    ShowFullName,
    Quit,

    // moving around
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    PageUp,
    PageDown,
    MoveToFirst,
    MoveToLast,
    FocusNext,
    FocusPrevious,
    Open,
    Confirm,
    Back,
    // in a field that offers what fits what is typed
    Complete,
    EarlierLines,
}

/// What an action is done to where it is typed, on the TUI's command line:
/// one of what it takes, after its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    /// What the help and the command line call it.
    pub name: &'static str,
    pub kind: Kind,
    /// Whether it may be left off. An action whose parameters are all left
    /// off, and may be, does what its key does.
    pub optional: bool,
}

/// What a [`Parameter`] is, which says what fits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Words nothing is offered for: a message, a room, an address.
    Text,
    /// A folder of the file system, by its path.
    Path,
    /// A video of the playlist, by its name.
    PlaylistVideo,
    /// A video of the library, or any name or URL.
    LibraryVideo,
    /// A library folder.
    LibraryFolder,
    /// A theme, by its name.
    Theme,
    /// A time span of the recently added videos, by its label.
    Timespan,
    /// A place in the playlist, counted from 1.
    Position,
}

impl Kind {
    /// Whether a value of it is a name that may hold spaces without
    /// quotes, where it is the one such of what an action takes: the words
    /// typed beyond what the action takes are part of it.
    pub const fn is_name(self) -> bool {
        !matches!(self, Kind::Position)
    }
}

const fn required(name: &'static str, kind: Kind) -> Parameter {
    Parameter {
        name,
        kind,
        optional: false,
    }
}

const fn optional(name: &'static str, kind: Kind) -> Parameter {
    Parameter {
        name,
        kind,
        optional: true,
    }
}

/// Who has to offer an [`Action`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Part of the core set of `client/ui/DESIGN.md` §3: every front end
    /// offers it.
    CoreSet,
    /// An extra of the TUI. It uses core's words like any other.
    Ratatui,
    /// Moving the cursor or the focus, or through what a field offers.
    /// Every front end has its own way to do that, and the TUI names its
    /// keys for it with these words.
    Movement,
}

impl Action {
    /// Every action.
    pub const ALL: &'static [Action] = <Action as VariantArray>::VARIANTS;

    /// The name of the action, as a control or a list of keys shows it.
    pub const fn label(self) -> &'static str {
        match self {
            Action::JoinRoom => "Join room",
            Action::SetReady => "Ready",
            Action::SendMessage => "Send message",
            Action::ShareVideo => "Share this video",
            Action::StopSharing => "Stop sharing",
            Action::StreamFromUser => "Stream from another user",
            Action::Play => "Play",
            Action::Remove => "Remove",
            Action::Move => "Move",
            Action::AddToPlaylist => "Add to playlist",
            Action::AddFromClipboard => "Add from clipboard",
            Action::ExtendDown => "Extend selection down",
            Action::ExtendUp => "Extend selection up",
            Action::SearchPlaylist => "Search playlist",
            Action::GoToPlaying => "Go to playing video",
            Action::GoToVideo => "Go to video",
            Action::UndoPlaylistChange => "Undo",
            Action::RedoPlaylistChange => "Redo",
            Action::OpenLibraryFolders => "Choose library folders",
            Action::AddLibraryFolder => "Add folder",
            Action::BrowseFolders => "Browse",
            Action::RemoveLibraryFolder => "Remove folder",
            Action::RescanLibrary => "Rescan library",
            Action::StopScan => "Stop scan",
            Action::SearchLibrary => "Search library",
            Action::ShowRecentlyAdded => "Show recently added",
            Action::ChooseTimespan => "Time span",
            Action::OpenSavedPlaylists => "Open saved playlist",
            Action::OpenSettings => "Settings",
            Action::SetRelay => "Relay",
            Action::SetPort => "Port",
            Action::SetJoinOnStart => "Join on start",
            Action::SetKeepSharing => "Keep sharing",
            Action::ChooseTheme => "Theme",
            Action::RestoreDefaults => "Restore defaults",
            Action::OpenHelp => "Help",
            Action::FilterHelp => "Filter",
            Action::OpenMenu => "Menu",
            Action::OpenCommandLine => "Command line",
            Action::CopyVideos => "Copy",
            Action::PasteVideos => "Paste",
            Action::ReverseSelection => "Reverse selection",
            Action::CopyName => "Copy name",
            Action::ShowFullName => "Show full name",
            Action::Quit => "Quit",
            Action::MoveUp => "Move up",
            Action::MoveDown => "Move down",
            Action::MoveLeft => "Move left",
            Action::MoveRight => "Move right",
            Action::PageUp => "Move up a page",
            Action::PageDown => "Move down a page",
            Action::MoveToFirst => "Move to first",
            Action::MoveToLast => "Move to last",
            Action::FocusNext => "Next",
            Action::FocusPrevious => "Previous",
            Action::Open => "Open",
            Action::Confirm => "Confirm",
            Action::Back => "Back",
            Action::Complete => "Complete",
            Action::EarlierLines => "Earlier lines",
        }
    }

    /// What the action is done to where it is typed, in the order it is
    /// typed in. Nothing for an action that is done to nothing.
    pub const fn parameters(self) -> &'static [Parameter] {
        const MESSAGE: &[Parameter] = &[required("message", Kind::Text)];
        const ROOM: &[Parameter] = &[
            optional("room", Kind::Text),
            optional("password", Kind::Text),
        ];
        const ADDRESS: &[Parameter] = &[required("address", Kind::Text)];
        const PORT: &[Parameter] = &[required("port", Kind::Text)];
        const WORDS: &[Parameter] = &[optional("words", Kind::Text)];
        const PATH: &[Parameter] = &[required("folder", Kind::Path)];
        const FOLDER: &[Parameter] = &[required("folder", Kind::LibraryFolder)];
        const VIDEO: &[Parameter] = &[required("video", Kind::PlaylistVideo)];
        const MOVE: &[Parameter] = &[
            required("video", Kind::PlaylistVideo),
            required("position", Kind::Position),
        ];
        const ADD: &[Parameter] = &[required("video", Kind::LibraryVideo)];
        const THEME: &[Parameter] = &[optional("theme", Kind::Theme)];
        const TIMESPAN: &[Parameter] = &[optional("time span", Kind::Timespan)];
        match self {
            Action::SendMessage => MESSAGE,
            Action::JoinRoom => ROOM,
            Action::SetRelay => ADDRESS,
            Action::SetPort => PORT,
            Action::SearchLibrary | Action::SearchPlaylist => WORDS,
            Action::AddLibraryFolder => PATH,
            Action::RemoveLibraryFolder => FOLDER,
            Action::Play | Action::Remove | Action::GoToVideo => VIDEO,
            Action::Move => MOVE,
            Action::AddToPlaylist => ADD,
            Action::ChooseTheme => THEME,
            Action::ChooseTimespan => TIMESPAN,
            _ => &[],
        }
    }

    /// What an action that opens something calls what it opened: a noun,
    /// as a title says it, where its label is a verb. Any other action is
    /// called by its label.
    pub const fn title(self) -> &'static str {
        match self {
            Action::OpenLibraryFolders => "Library folders",
            Action::ShowRecentlyAdded => "Recently added videos",
            Action::OpenSavedPlaylists => "Saved playlists",
            action => action.label(),
        }
    }

    /// What the action does, in a sentence, as the help shows it.
    pub const fn description(self) -> &'static str {
        match self {
            Action::JoinRoom => "Enter a room with a username, a room name and a password.",
            Action::SetReady => "Tell the room whether you are ready to watch.",
            Action::SendMessage => "Send what you wrote to the chat.",
            Action::ShareVideo => "Offer your copy of the playing video to the room.",
            Action::StopSharing => "Stop offering your copy of the playing video.",
            Action::StreamFromUser => {
                "Watch the playing video from a copy someone in the room shares."
            }
            Action::Play => "Play this video for the room.",
            Action::Remove => "Take the videos off the playlist.",
            Action::Move => "Move the videos to another place in the playlist.",
            Action::AddToPlaylist => {
                "Add the videos to the playlist, below the current one or at the end."
            }
            Action::AddFromClipboard => "Add the name or URL in the clipboard to the playlist.",
            Action::ExtendDown => "Take videos below the selection into it.",
            Action::ExtendUp => "Take videos above the selection into it.",
            Action::SearchPlaylist => "Find videos in the playlist by a part of their name.",
            Action::GoToPlaying => "Move to the video that is playing.",
            Action::GoToVideo => "Move to the video the search found.",
            Action::UndoPlaylistChange => {
                "Set the playlist back to how it was before its last change, for the whole room."
            }
            Action::RedoPlaylistChange => {
                "Make the playlist change that was undone again, for the whole room."
            }
            Action::OpenLibraryFolders => "Choose the folders your library is scanned from.",
            Action::AddLibraryFolder => "Add a folder to scan for videos.",
            Action::BrowseFolders => "Pick a folder to scan for videos.",
            Action::RemoveLibraryFolder => "Stop scanning this folder.",
            Action::RescanLibrary => "Scan your library folders again.",
            Action::StopScan => "Stop the running scan.",
            Action::SearchLibrary => "Find videos in your library by a part of their name.",
            Action::ShowRecentlyAdded => "Show the videos that came into your library lately.",
            Action::ChooseTimespan => {
                "Choose how far back recently added videos go: a day, a week or a month."
            }
            Action::OpenSavedPlaylists => "Browse the playlists saved from your rooms.",
            Action::OpenSettings => "Change how niketsu joins, shares and looks.",
            Action::SetRelay => "The address of the relay that rooms are found through.",
            Action::SetPort => "The port of the relay.",
            Action::SetJoinOnStart => "Join the last room when niketsu starts.",
            Action::SetKeepSharing => {
                "Go on sharing with each new playing video that is in your library."
            }
            Action::ChooseTheme => "Choose the colours of niketsu.",
            Action::RestoreDefaults => {
                "Set the settings back to what niketsu starts with; your library folders stay."
            }
            Action::OpenHelp => "Show every action and how to trigger it.",
            Action::FilterHelp => {
                "Show only the actions that fit what you type: a part of a name, a key or what it does."
            }
            Action::OpenMenu => "Show the actions that belong to no pane.",
            Action::OpenCommandLine => "Type an action instead of pressing its key.",
            Action::CopyVideos => "Copy the videos to paste them elsewhere in the playlist.",
            Action::PasteVideos => "Add the copied or removed videos below the current one.",
            Action::ReverseSelection => "Turn the order of the videos in the selection around.",
            Action::CopyName => "Copy the name of the video to the clipboard.",
            Action::ShowFullName => "Show a name that is cut off in full.",
            Action::Quit => "Leave niketsu.",
            Action::MoveUp => "Move up by one.",
            Action::MoveDown => "Move down by one.",
            Action::MoveLeft => "Move to the left.",
            Action::MoveRight => "Move to the right.",
            Action::PageUp => "Move up by several.",
            Action::PageDown => "Move down by several.",
            Action::MoveToFirst => "Move to the first.",
            Action::MoveToLast => "Move to the last.",
            Action::FocusNext => "Move on to the next pane, field or tab.",
            Action::FocusPrevious => "Move back to the previous pane, field or tab.",
            Action::Open => "Go into the pane to act on what it holds.",
            Action::Confirm => "Take over what you typed.",
            Action::Back => "Leave where you are and drop what you typed.",
            Action::Complete => "Fill in the next of what fits what is typed.",
            Action::EarlierLines => "Bring back a line typed before.",
        }
    }

    /// Who has to offer the action.
    pub const fn scope(self) -> Scope {
        match self {
            Action::JoinRoom
            | Action::SetReady
            | Action::SendMessage
            | Action::ShareVideo
            | Action::StopSharing
            | Action::StreamFromUser
            | Action::Play
            | Action::Remove
            | Action::Move
            | Action::AddToPlaylist
            | Action::AddFromClipboard
            | Action::ExtendDown
            | Action::ExtendUp
            | Action::SearchPlaylist
            | Action::GoToPlaying
            | Action::GoToVideo
            | Action::UndoPlaylistChange
            | Action::RedoPlaylistChange
            | Action::OpenLibraryFolders
            | Action::AddLibraryFolder
            | Action::BrowseFolders
            | Action::RemoveLibraryFolder
            | Action::RescanLibrary
            | Action::StopScan
            | Action::SearchLibrary
            | Action::ShowRecentlyAdded
            | Action::ChooseTimespan
            | Action::OpenSavedPlaylists
            | Action::OpenSettings
            | Action::SetRelay
            | Action::SetPort
            | Action::SetJoinOnStart
            | Action::SetKeepSharing
            | Action::ChooseTheme
            | Action::RestoreDefaults
            | Action::OpenHelp
            | Action::FilterHelp
            | Action::ShowFullName => Scope::CoreSet,
            Action::OpenMenu
            | Action::OpenCommandLine
            | Action::CopyVideos
            | Action::PasteVideos
            | Action::ReverseSelection
            | Action::CopyName
            | Action::Quit => Scope::Ratatui,
            Action::MoveUp
            | Action::MoveDown
            | Action::MoveLeft
            | Action::MoveRight
            | Action::PageUp
            | Action::PageDown
            | Action::MoveToFirst
            | Action::MoveToLast
            | Action::FocusNext
            | Action::FocusPrevious
            | Action::Open
            | Action::Confirm
            | Action::Back
            | Action::Complete
            | Action::EarlierLines => Scope::Movement,
        }
    }
}

/// What a platform offers: every action but those it cannot do, which it
/// says once, as niketsu is built for it. A page cannot share a video, for
/// one. Nothing is offered of such an action, and core does nothing a user
/// asks for by it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offered {
    cannot: &'static [Action],
}

impl Offered {
    /// Every action but those of `cannot`.
    pub const fn all_but(cannot: &'static [Action]) -> Self {
        Self { cannot }
    }

    /// Whether `action` is offered here.
    pub fn contains(self, action: Action) -> bool {
        !self.cannot.contains(&action)
    }
}

/// An action is searched for by its label.
impl FuzzyEntry for Action {
    fn key(&self) -> &str {
        self.label()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// The words `client/ui/DESIGN.md` §8 rules out on top of the "Never
    /// say" column of §4, which `tests/vocabulary.rs` checks.
    const WORDS_OF_THE_CODE: [&str; 7] = [
        "client",
        "peer",
        "provider",
        "internal",
        "notification",
        "widget",
        "core",
    ];

    fn words(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_alphabetic())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    }

    #[test]
    fn every_action_has_a_label_of_its_own() {
        let mut labels = HashSet::new();
        for action in Action::ALL {
            assert!(labels.insert(action.label()), "{action:?} shares its label");
        }
    }

    #[test]
    fn labels_are_names_in_sentence_case() {
        for action in Action::ALL {
            let label = action.label();
            let mut words = label.split(' ');
            let first = words.next().expect("a word");
            assert!(
                first.starts_with(char::is_uppercase),
                "{label:?} starts in lower case"
            );
            for word in words {
                // a name like URL aside, only the first word is capitalised
                let shouts = word.chars().all(char::is_uppercase);
                assert!(
                    shouts || word.starts_with(char::is_lowercase),
                    "{label:?} is in title case"
                );
            }
            assert!(
                label.ends_with(char::is_alphanumeric),
                "{label:?} ends in punctuation"
            );
        }
    }

    #[test]
    fn descriptions_are_plain_sentences() {
        for action in Action::ALL {
            let description = action.description();
            assert!(
                description.starts_with(char::is_uppercase),
                "{description:?} starts in lower case"
            );
            assert!(
                description.ends_with('.'),
                "{description:?} does not end in a full stop"
            );
            assert!(!description.contains('!'), "{description:?} exclaims");
        }
    }

    #[test]
    fn no_word_of_the_code_is_shown() {
        for action in Action::ALL {
            for text in [action.label(), action.description()] {
                for word in words(text) {
                    assert!(
                        !WORDS_OF_THE_CODE.contains(&word.as_str()),
                        "{text:?} says {word:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_vocabulary_names_the_actions() {
        // the "Say" column of `client/ui/DESIGN.md` §4, where it names an
        // action
        let said = [
            (Action::JoinRoom, "Join room"),
            (Action::OpenLibraryFolders, "Library folders"),
            (Action::RescanLibrary, "Rescan library"),
            (Action::StopScan, "Stop scan"),
            (Action::SearchLibrary, "Search library"),
            (Action::Play, "Play"),
            (Action::Remove, "Remove"),
            (Action::AddToPlaylist, "Add to playlist"),
            (Action::ShareVideo, "Share this video"),
            (Action::StopSharing, "Stop sharing"),
            (Action::StreamFromUser, "Stream from another user"),
            (Action::SetJoinOnStart, "Join on start"),
            (Action::SetKeepSharing, "Keep sharing"),
            (Action::OpenSettings, "Settings"),
            (Action::OpenMenu, "Menu"),
        ];
        for (action, title) in said {
            assert_eq!(action.title(), title);
        }
    }

    /// An action that opens something is named by a verb, and what it
    /// opened by a noun (`client/ui/DESIGN.md` §2 rule 7).
    #[test]
    fn what_opens_is_a_verb_and_what_it_opened_a_noun() {
        let opens = [
            (
                Action::OpenLibraryFolders,
                "Choose library folders",
                "Library folders",
            ),
            (
                Action::ShowRecentlyAdded,
                "Show recently added",
                "Recently added videos",
            ),
            (
                Action::OpenSavedPlaylists,
                "Open saved playlist",
                "Saved playlists",
            ),
        ];
        for (action, label, title) in opens {
            assert_eq!((action.label(), action.title()), (label, title));
        }
    }

    #[test]
    fn every_scope_has_actions() {
        for scope in [Scope::CoreSet, Scope::Ratatui, Scope::Movement] {
            assert!(Action::ALL.iter().any(|action| action.scope() == scope));
        }
    }
}
