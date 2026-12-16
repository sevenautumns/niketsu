//! The words an app shows, which are core's: what an action is called, a
//! field, a part of the window. An app writes none of its own
//! (`client/ui/DESIGN.md` §2).

use std::time::Duration;

use niketsu::ui::{Listed, cut_off_note, nothing_listed};

use crate::state::Said;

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
    SkipBack,
    SkipForward,
    FullScreen,
    LeaveFullScreen,
    Playback,
    Speed,
    Audio,
    Subtitles,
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

/// What the program is called.
#[uniffi::export]
pub fn program_name() -> String {
    niketsu::ui::NAME.to_string()
}

/// The name of an action, as its control shows it.
#[uniffi::export]
pub fn action_label(action: Action) -> String {
    action.label().to_string()
}

/// What an action that opens something calls what it opened.
#[uniffi::export]
pub fn action_title(action: Action) -> String {
    action.title().to_string()
}

/// What is said at a list of `found` videos that a search gave: that it is
/// empty, or that it was cut off.
#[uniffi::export]
pub fn found_note(found: u32) -> Option<Said> {
    let (note, tone) = match found {
        0 => {
            let (note, tone) = nothing_listed(Listed::Found);
            (note.to_string(), tone)
        }
        _ => cut_off_note(found as usize)?,
    };
    Some(Said::new(note, tone))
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

/// How far the two controls that skip go.
#[uniffi::export]
pub fn skip() -> Duration {
    PlayerControl::SKIP
}

/// The speeds to choose from, the slowest first.
#[uniffi::export]
pub fn speeds() -> Vec<f64> {
    PlayerControl::SPEEDS.to_vec()
}

/// A speed the way a person reads it: `1.25×`.
#[uniffi::export]
pub fn speed_name(speed: f64) -> String {
    niketsu::ui::speed_name(speed)
}

/// Heads the controls of the player that reach everyone in the room.
#[uniffi::export]
pub fn for_the_room() -> String {
    PlayerControl::FOR_THE_ROOM.to_string()
}

/// Heads the controls of the player that the room does not hear of.
#[uniffi::export]
pub fn only_for_you() -> String {
    PlayerControl::ONLY_FOR_YOU.to_string()
}

/// The choice of no subtitles.
#[uniffi::export]
pub fn no_subtitles() -> String {
    PlayerControl::NO_SUBTITLES.to_string()
}

/// What to call a track. `language` is the name of its language and not the
/// code the track has, which a platform knows the name for.
#[uniffi::export]
pub fn track_name(number: i64, title: Option<String>, language: Option<String>) -> String {
    niketsu::ui::track_name(number, title.as_deref(), language.as_deref())
}

/// How many videos something is about, in words.
#[uniffi::export]
pub fn video_count(videos: u32) -> String {
    niketsu::ui::video_count(videos as usize)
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
