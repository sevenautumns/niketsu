//! What a page is handed, as JSON. The names are those of the values the
//! app's screens are handed (`Shown` and `Words` in
//! `client/android/ui/src/commonMain/kotlin/de/autumnal/niketsu/ui/Shown.kt`),
//! so that a page reads them as they are. A time is in milliseconds since
//! 1970, a length of time in seconds.

use niketsu::ui::{Action, Pane, PlayerControl, TextField, Timespan};
use serde::Serialize;
use serde_json::Value;

use crate::state::{ChatLine, PlaylistVideo, Said, State, User};
use crate::words::{
    action_description, action_label, action_title, field_label, field_placeholder, for_the_room,
    no_library_folders, no_subtitles, only_for_you, pane_title, player_control_label, playing_mark,
    program_name, same_as_system, skip, speed_name, speeds, system_theme, themes, timespan_label,
    usual_timespan,
};

/// What niketsu shows at one moment.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shown {
    in_room: bool,
    joining: bool,
    room: Said,
    room_note: Said,
    room_failure: Option<Said>,
    ready: bool,
    users: Vec<User>,
    playlist: Vec<PlaylistVideo>,
    playlist_note: Option<Said>,
    can_undo: bool,
    can_redo: bool,
    playing: Option<String>,
    can_stream: bool,
    can_share: bool,
    sharing: bool,
    sharing_note: Option<Said>,
    library: String,
    scanning: bool,
    folders: Vec<Folder>,
    chat: Vec<ChatLine>,
    join_form: JoinForm,
    settings: Settings,
    /// The actions offered nowhere here, by their names.
    not_offered: Vec<Action>,
}

/// A folder of the library, by the name the page gave it, which is all it
/// is asked for by.
#[derive(Serialize)]
struct Folder {
    id: String,
    name: String,
    /// A page knows no place of it.
    place: Option<String>,
}

#[derive(Serialize)]
struct JoinForm {
    username: String,
    room: String,
    password: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    relay: String,
    port: u16,
    join_on_start: bool,
    keep_sharing: bool,
}

impl From<&State> for Shown {
    fn from(state: &State) -> Self {
        let settings = state.settings();
        let folder = |name: String| Folder {
            id: name.clone(),
            name,
            place: None,
        };
        let not_offered = Action::ALL.iter().copied();
        Self {
            in_room: state.in_room(),
            joining: state.joining(),
            room: state.room(),
            room_note: state.room_note(),
            room_failure: state.room_failure(),
            ready: state.ready(),
            users: state.users(),
            playlist: state.playlist(),
            playlist_note: state.playlist_note(),
            can_undo: state.can_undo(),
            can_redo: state.can_redo(),
            playing: state.playing(),
            can_stream: state.can_stream(),
            can_share: state.can_share(),
            sharing: state.sharing(),
            sharing_note: state.sharing_note(),
            library: state.library(),
            scanning: state.scanning(),
            folders: settings.folders.into_iter().map(folder).collect(),
            chat: state.chat(),
            join_form: JoinForm {
                username: settings.username,
                room: settings.room,
                password: settings.password,
            },
            settings: Settings {
                relay: settings.relay,
                port: settings.port,
                join_on_start: settings.join_on_start,
                keep_sharing: settings.keep_sharing,
            },
            not_offered: not_offered.filter(|it| !state.offers(*it)).collect(),
        }
    }
}

fn value(value: impl Serialize) -> Value {
    serde_json::to_value(value).expect("what is shown has text for keys")
}

/// Every word the screens show that is in no state. What is worked out of
/// a number or of what is typed is not among them: a page asks for it by
/// the function of the same name.
pub(crate) fn words() -> Value {
    let label = |action| value(action_label(action));
    let title = |action| value(action_title(action));
    let control = |control| value(player_control_label(control));
    let pane = |pane| value(pane_title(pane));
    let field = |field: TextField| {
        let (label, placeholder) = (field_label(field), field_placeholder(field));
        value(serde_json::json!({ "label": label, "placeholder": placeholder }))
    };
    let timespans = Timespan::ALL.iter().map(|it| {
        let pair = (*it, timespan_label(*it));
        value(serde_json::json!({ "first": pair.0, "second": pair.1 }))
    });
    let speeds = speeds().into_iter().map(|speed| {
        let name = speed_name(speed);
        value(serde_json::json!({ "speed": speed, "name": name }))
    });
    let words = [
        ("niketsu", value(program_name())),
        ("menu", label(Action::OpenMenu)),
        ("joinRoom", label(Action::JoinRoom)),
        ("back", label(Action::Back)),
        ("ready", label(Action::SetReady)),
        ("play", label(Action::Play)),
        ("remove", label(Action::Remove)),
        ("move", label(Action::Move)),
        ("showFullName", label(Action::ShowFullName)),
        ("undo", label(Action::UndoPlaylistChange)),
        ("redo", label(Action::RedoPlaylistChange)),
        ("streamFromUser", label(Action::StreamFromUser)),
        ("shareVideo", label(Action::ShareVideo)),
        ("addToPlaylist", label(Action::AddToPlaylist)),
        ("addFromClipboard", label(Action::AddFromClipboard)),
        ("libraryFolders", title(Action::OpenLibraryFolders)),
        ("addFolder", label(Action::AddLibraryFolder)),
        ("removeFolder", label(Action::RemoveLibraryFolder)),
        ("rescanLibrary", label(Action::RescanLibrary)),
        ("stopScan", label(Action::StopScan)),
        ("searchPlaylist", label(Action::SearchPlaylist)),
        ("goToPlaying", label(Action::GoToPlaying)),
        ("savedPlaylists", title(Action::OpenSavedPlaylists)),
        ("recentlyAdded", title(Action::ShowRecentlyAdded)),
        ("timespans", Value::Array(timespans.collect())),
        ("usualTimespan", value(usual_timespan())),
        ("settings", label(Action::OpenSettings)),
        ("joinOnStart", label(Action::SetJoinOnStart)),
        ("keepSharing", label(Action::SetKeepSharing)),
        ("confirm", label(Action::Confirm)),
        ("restoreDefaults", label(Action::RestoreDefaults)),
        ("theme", label(Action::ChooseTheme)),
        ("sameAsSystem", value(same_as_system())),
        ("themes", value(themes())),
        ("light", value(system_theme(false))),
        ("dark", value(system_theme(true))),
        ("help", label(Action::OpenHelp)),
        ("helpDoes", value(action_description(Action::OpenHelp))),
        ("sendMessage", label(Action::SendMessage)),
        ("resume", control(PlayerControl::Resume)),
        ("pause", control(PlayerControl::Pause)),
        ("position", control(PlayerControl::Position)),
        ("skipBack", control(PlayerControl::SkipBack)),
        ("skipForward", control(PlayerControl::SkipForward)),
        ("skip", value(skip().as_secs_f64())),
        ("fullScreen", control(PlayerControl::FullScreen)),
        ("leaveFullScreen", control(PlayerControl::LeaveFullScreen)),
        ("playback", control(PlayerControl::Playback)),
        ("forTheRoom", value(for_the_room())),
        ("onlyForYou", value(only_for_you())),
        ("speed", control(PlayerControl::Speed)),
        ("speeds", Value::Array(speeds.collect())),
        ("audio", control(PlayerControl::Audio)),
        ("subtitles", control(PlayerControl::Subtitles)),
        ("noSubtitles", value(no_subtitles())),
        ("chat", pane(Pane::Chat)),
        ("playlist", pane(Pane::Playlist)),
        ("users", pane(Pane::Users)),
        ("library", pane(Pane::Library)),
        ("noFolders", value(no_library_folders())),
        ("username", field(TextField::Username)),
        ("room", field(TextField::Room)),
        ("password", field(TextField::Password)),
        ("message", field(TextField::Message)),
        ("librarySearch", field(TextField::LibrarySearch)),
        ("playlistSearch", field(TextField::PlaylistSearch)),
        ("savedSearch", field(TextField::SavedPlaylistSearch)),
        ("helpFilter", field(TextField::HelpFilter)),
        ("relay", field(TextField::Relay)),
        ("port", field(TextField::Port)),
        ("playingMark", value(playing_mark())),
    ];
    let words = words
        .into_iter()
        .map(|(name, word)| (name.to_string(), word));
    Value::Object(words.collect())
}

#[cfg(test)]
mod tests {
    use niketsu::config::Config;
    use niketsu::ui::{Offered, UiState};

    use super::*;

    const SCREENS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../android/ui/src/commonMain/kotlin/de/autumnal/niketsu/ui/Shown.kt"
    );

    /// The names of the values of the screens' `class` that are no
    /// functions.
    fn of_the_screens(class: &str) -> Vec<String> {
        let screens = std::fs::read_to_string(SCREENS).unwrap();
        let (_, class) = screens
            .split_once(&format!("data class {class}(\n"))
            .unwrap();
        let (class, _) = class.split_once("\n)\n").unwrap();
        let values = class.lines().filter_map(|line| {
            let (name, kind) = line.trim().strip_prefix("val ")?.split_once(": ")?;
            (!kind.starts_with('(')).then(|| name.to_string())
        });
        values.collect()
    }

    fn names(json: Value) -> Vec<String> {
        let mut names: Vec<String> = json.as_object().unwrap().keys().cloned().collect();
        names.sort();
        names
    }

    #[test]
    fn a_page_is_handed_what_the_screens_are_by_their_names() {
        let state = State::new(UiState::new(&Config::default(), Offered::default()));
        let shown = names(value(Shown::from(&state)));
        let missing = of_the_screens("Shown").into_iter();
        let missing: Vec<String> = missing.filter(|it| !shown.contains(it)).collect();
        assert_eq!(missing, [""; 0]);

        let mut words = of_the_screens("Words");
        words.sort();
        assert_eq!(names(super::words()), words);
    }
}
