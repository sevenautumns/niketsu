//! The words an app shows, which are core's: what an action is called, a
//! field, a part of the window. An app writes none of its own
//! (`client/ui/DESIGN.md` §2).

use std::time::Duration;

use niketsu::ui::{
    LibraryStatus, Offered, Scope, Theme as CoreTheme, cut_off_note, help_fits, nothing_listed,
};
use serde::Serialize;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

use crate::state::Said;

type Action = niketsu::ui::Action;
type Listed = niketsu::ui::Listed;
type Pane = niketsu::ui::Pane;
type PlayerControl = niketsu::ui::PlayerControl;
type TextField = niketsu::ui::TextField;
type Timespan = niketsu::ui::Timespan;

/// Something a user can do.
#[cfg(uniffi)]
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
#[cfg(uniffi)]
#[uniffi::remote(Enum)]
pub enum Pane {
    Users,
    Chat,
    Message,
    Library,
    Playlist,
}

/// A control of the player that an app draws itself.
#[cfg(uniffi)]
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
#[cfg(uniffi)]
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

/// A list that can be empty.
#[cfg(uniffi)]
#[uniffi::remote(Enum)]
pub enum Listed {
    Found,
    RecentlyAdded,
}

/// How far back the recently added videos go.
#[cfg(uniffi)]
#[uniffi::remote(Enum)]
pub enum Timespan {
    Day,
    Week,
    Month,
}

/// A theme, as the palette it is made of. A colour is `0xRRGGBB`.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
pub struct Theme {
    pub name: String,
    pub background: u32,
    pub text: u32,
    pub accent: u32,
    pub good: u32,
    pub warning: u32,
    pub error: u32,
}

impl From<CoreTheme> for Theme {
    fn from(theme: CoreTheme) -> Self {
        Self {
            name: theme.name.to_string(),
            background: theme.background,
            text: theme.text,
            accent: theme.accent,
            good: theme.good,
            warning: theme.warning,
            error: theme.error,
        }
    }
}

/// Every theme, in the order a list offers them.
#[cfg_attr(uniffi, uniffi::export)]
pub fn themes() -> Vec<Theme> {
    CoreTheme::ALL.iter().copied().map(Theme::from).collect()
}

/// What a system looks like that is set to light, or to dark.
#[cfg_attr(uniffi, uniffi::export)]
pub fn system_theme(dark: bool) -> Theme {
    match dark {
        true => CoreTheme::DARK.into(),
        false => CoreTheme::LIGHT.into(),
    }
}

/// The choice of the [`system_theme`].
#[cfg_attr(uniffi, uniffi::export)]
pub fn same_as_system() -> String {
    CoreTheme::SAME_AS_SYSTEM.to_string()
}

/// What the program is called.
#[cfg_attr(uniffi, uniffi::export)]
pub fn program_name() -> String {
    niketsu::ui::NAME.to_string()
}

/// The name of an action, as its control shows it.
#[cfg_attr(uniffi, uniffi::export)]
pub fn action_label(action: Action) -> String {
    action.label().to_string()
}

/// What an action that opens something calls what it opened.
#[cfg_attr(uniffi, uniffi::export)]
pub fn action_title(action: Action) -> String {
    action.title().to_string()
}

/// What the action does, in a sentence.
#[cfg_attr(uniffi, uniffi::export)]
pub fn action_description(action: Action) -> String {
    action.description().to_string()
}

/// Of the core set, what a phone has no use for: a finger picks each video by
/// itself, and the folder to add is picked in the system's picker.
const NOT_ON_A_PHONE: [Action; 3] = [Action::ExtendDown, Action::ExtendUp, Action::BrowseFolders];

/// What the help of an app shows for what was typed into its filter: the
/// core set, but what the platform cannot do, and that niketsu can be
/// left. No key triggers any of it here.
#[cfg_attr(uniffi, uniffi::export)]
pub fn help(typed: String) -> Vec<Action> {
    let here = Offered::all_but(crate::CANNOT);
    let offered = |action: &Action| match action.scope() {
        Scope::CoreSet => !NOT_ON_A_PHONE.contains(action) && here.contains(*action),
        _ => *action == Action::Quit,
    };
    let actions = Action::ALL.iter().copied().filter(offered);
    actions
        .filter(|action| help_fits(&typed, *action, ""))
        .collect()
}

/// What is said at a list of `rows` rows: that it is empty, or that it was
/// cut off.
#[cfg_attr(uniffi, uniffi::export)]
pub fn list_note(list: Listed, rows: u32) -> Option<Said> {
    let (note, tone) = match rows {
        0 => {
            let (note, tone) = nothing_listed(list);
            (note.to_string(), tone)
        }
        _ => cut_off_note(rows as usize)?,
    };
    Some(Said::new(note, tone))
}

#[cfg_attr(uniffi, uniffi::export)]
pub fn timespan_label(timespan: Timespan) -> String {
    timespan.label().to_string()
}

/// The time span until another is picked.
#[cfg_attr(uniffi, uniffi::export)]
pub fn usual_timespan() -> Timespan {
    Timespan::default()
}

/// The port typed into the settings, if it is one.
#[cfg_attr(uniffi, uniffi::export)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn typed_port(typed: String) -> Option<u16> {
    niketsu::ui::typed_port(&typed)
}

/// What is said while the port typed is none.
#[cfg_attr(uniffi, uniffi::export)]
pub fn port_note(typed: String) -> Option<Said> {
    let (note, tone) = niketsu::ui::port_note(&typed)?;
    Some(Said::new(note, tone))
}

#[cfg_attr(uniffi, uniffi::export)]
pub fn pane_title(pane: Pane) -> String {
    pane.title().to_string()
}

/// What stands where the library would be searched while it has no folders.
#[cfg_attr(uniffi, uniffi::export)]
pub fn no_library_folders() -> String {
    LibraryStatus::NO_FOLDERS.to_string()
}

/// The name of a control that shows a glyph, for who does not see that.
#[cfg_attr(uniffi, uniffi::export)]
pub fn player_control_label(control: PlayerControl) -> String {
    control.label().to_string()
}

/// How far the two controls that skip go.
#[cfg_attr(uniffi, uniffi::export)]
pub fn skip() -> Duration {
    PlayerControl::SKIP
}

/// The speeds to choose from, the slowest first.
#[cfg_attr(uniffi, uniffi::export)]
pub fn speeds() -> Vec<f64> {
    PlayerControl::SPEEDS.to_vec()
}

/// A speed the way a person reads it: `1.25×`.
#[cfg_attr(uniffi, uniffi::export)]
pub fn speed_name(speed: f64) -> String {
    niketsu::ui::speed_name(speed)
}

/// Heads the controls of the player that reach everyone in the room.
#[cfg_attr(uniffi, uniffi::export)]
pub fn for_the_room() -> String {
    PlayerControl::FOR_THE_ROOM.to_string()
}

/// Heads the controls of the player that the room does not hear of.
#[cfg_attr(uniffi, uniffi::export)]
pub fn only_for_you() -> String {
    PlayerControl::ONLY_FOR_YOU.to_string()
}

/// The choice of no subtitles.
#[cfg_attr(uniffi, uniffi::export)]
pub fn no_subtitles() -> String {
    PlayerControl::NO_SUBTITLES.to_string()
}

/// What to call a track. `language` is the name of its language and not the
/// code the track has, which a platform knows the name for.
// a page has no tracks yet
#[cfg(uniffi)]
#[uniffi::export]
pub fn track_name(number: i64, title: Option<String>, language: Option<String>) -> String {
    niketsu::ui::track_name(number, title.as_deref(), language.as_deref())
}

/// How many videos something is about, in words.
#[cfg_attr(uniffi, uniffi::export)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn video_count(videos: u32) -> String {
    niketsu::ui::video_count(videos as usize)
}

#[cfg_attr(uniffi, uniffi::export)]
pub fn field_label(field: TextField) -> String {
    field.label().to_string()
}

/// What to type into a field, shown while it is empty.
#[cfg_attr(uniffi, uniffi::export)]
pub fn field_placeholder(field: TextField) -> String {
    field.placeholder().to_string()
}

/// Marks the playing video.
#[cfg_attr(uniffi, uniffi::export)]
pub fn playing_mark() -> String {
    niketsu::ui::PlaylistRow::PLAYING.to_string()
}

/// A position in a video the way a person reads it: `12:34`.
#[cfg_attr(uniffi, uniffi::export)]
pub fn clock(position: Duration) -> String {
    niketsu::ui::clock(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests of the app's screens run without the bindings, and write
    /// its words down again.
    const SCENE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../android/ui/src/jvmTest/kotlin/de/autumnal/niketsu/ui/Scene.kt"
    );

    /// Every word core has for a screen of the app.
    fn said() -> Vec<&'static str> {
        let mut said = vec![
            niketsu::ui::NAME,
            niketsu::ui::PlaylistRow::PLAYING,
            CoreTheme::SAME_AS_SYSTEM,
            PlayerControl::FOR_THE_ROOM,
            PlayerControl::ONLY_FOR_YOU,
            PlayerControl::NO_SUBTITLES,
            nothing_listed(Listed::Found).0,
            nothing_listed(Listed::RecentlyAdded).0,
            LibraryStatus::NO_FOLDERS,
        ];
        said.extend(niketsu::ui::port_note("").map(|(note, _)| note));
        let actions = Action::ALL.iter();
        said.extend(actions.flat_map(|it| [it.label(), it.title(), it.description()]));
        said.extend(PlayerControl::ALL.iter().map(|it| it.label()));
        said.extend(Pane::ALL.iter().map(|it| it.title()));
        said.extend(Timespan::ALL.iter().map(|it| it.label()));
        let fields = TextField::ALL.iter();
        said.extend(fields.flat_map(|it| [it.label(), it.placeholder()]));
        said
    }

    #[test]
    fn the_scene_of_the_screens_says_cores_words() {
        let scene = std::fs::read_to_string(SCENE).unwrap();
        let (_, words) = scene.split_once("val words = Words(\n").unwrap();
        let (words, _) = words.split_once("\n)\n").unwrap();
        // every other piece between two quotes is a word, and one that
        // starts with a number is worked out
        let words = words.split('"').skip(1).step_by(2);
        let words = words.filter(|it| !it.starts_with(|first: char| "$0123456789".contains(first)));
        let said = said();
        let others: Vec<&str> = words.filter(|it| !said.contains(it)).collect();
        assert_eq!(others, [""; 0]);
    }
}
