//! The words an app shows, which are core's: what an action is called, a
//! field, a part of the window. An app writes none of its own
//! (`client/ui/DESIGN.md` §2).

use std::time::Duration;

type Action = niketsu::ui::Action;
type Pane = niketsu::ui::Pane;
type PlayerControl = niketsu::ui::PlayerControl;
type TextField = niketsu::ui::TextField;

/// Something a user can do.
#[uniffi::remote(Enum)]
pub enum Action {
    JoinRoom,
    SetReady,
    SendMessage,
    ShareVideo,
    StopSharing,
    StreamFromUser,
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
    OpenSettings,
    SetRelay,
    SetPort,
    SetJoinOnStart,
    SetKeepSharing,
    ChooseTheme,
    RestoreDefaults,
    OpenHelp,
    FilterHelp,
    OpenMenu,
    OpenCommandLine,
    CopyVideos,
    PasteVideos,
    ReverseSelection,
    CopyName,
    ShowFullName,
    Quit,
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
    Complete,
    EarlierLines,
}

/// A part of what niketsu shows.
#[uniffi::remote(Enum)]
pub enum Pane {
    Users,
    Chat,
    Message,
    Library,
    Playlist,
}

/// A control of the player that an app draws itself.
#[uniffi::remote(Enum)]
pub enum PlayerControl {
    Resume,
    Pause,
    Position,
}

/// A field the user types into.
#[uniffi::remote(Enum)]
pub enum TextField {
    Username,
    Room,
    Password,
    Relay,
    Port,
    Message,
    LibraryFolder,
    LibrarySearch,
    PlaylistSearch,
    SavedPlaylistSearch,
    CommandLine,
    HelpFilter,
}

/// The name of an action, as its control shows it.
#[uniffi::export]
pub fn action_label(action: Action) -> String {
    action.label().to_string()
}

#[uniffi::export]
pub fn pane_title(pane: Pane) -> String {
    pane.title().to_string()
}

/// The name of a control that shows a glyph, for who does not see that.
#[uniffi::export]
pub fn player_control_label(control: PlayerControl) -> String {
    control.label().to_string()
}

#[uniffi::export]
pub fn field_label(field: TextField) -> String {
    field.label().to_string()
}

/// What to type into a field, shown while it is empty.
#[uniffi::export]
pub fn field_placeholder(field: TextField) -> String {
    field.placeholder().to_string()
}

/// Marks the playing video.
#[uniffi::export]
pub fn playing_mark() -> String {
    niketsu::ui::PlaylistRow::PLAYING.to_string()
}

/// A position in a video the way a person reads it: `12:34`.
#[uniffi::export]
pub fn clock(position: Duration) -> String {
    niketsu::ui::clock(position)
}
