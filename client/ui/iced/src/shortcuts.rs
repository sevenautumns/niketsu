//! What the window offers, in one table.
//!
//! [`BINDINGS`] says which [`Action`] is offered where, and what triggers
//! it besides its control: a key, or what the mouse does to a row of a
//! list. A key press is looked up in it, and the help is written from it.
//! No other place names a key: to bind one, add it to a row here.
//!
//! What the mouse does is said here and done where it happens: the row
//! that is clicked or dragged sends a message of its own.
//!
//! This follows `client/ui/DESIGN.md` §2, rules 9 and 10.

use Action as A;
use Input as I;
use Section as S;
use iced::keyboard;
use iced::keyboard::Modifiers;
use iced::keyboard::key::Named;
use niketsu_core::ui::{Action, Pane};

use crate::perform::Place;
use crate::widget::search::Search;

/// A key the window answers to, wherever in a place the user is: a key
/// of the keyboard and what is held with it. Its name is written from the
/// same value a press is matched by, so the help and a hover cannot name
/// another key than the one that works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    /// Held with Ctrl, or with Cmd on macOS: so held, a key is left to the
    /// window by a field that has the keyboard, unless it writes a
    /// character, as Ctrl with a comma or a space does.
    command: bool,
    shift: bool,
    code: Code,
}

/// A key of the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    Up,
    Down,
    Enter,
    Esc,
    Space,
    Tab,
    Del,
    F1,
    F5,
    /// A letter, in lower case.
    Letter(char),
}

impl Key {
    const fn plain(code: Code) -> Self {
        Self {
            command: false,
            shift: false,
            code,
        }
    }

    const fn ctrl(code: Code) -> Self {
        Self {
            command: true,
            ..Self::plain(code)
        }
    }

    const fn shift(self) -> Self {
        Self {
            shift: true,
            ..self
        }
    }

    pub const UP: Key = Key::plain(Code::Up);
    pub const DOWN: Key = Key::plain(Code::Down);
    pub const SHIFT_UP: Key = Key::plain(Code::Up).shift();
    pub const SHIFT_DOWN: Key = Key::plain(Code::Down).shift();
    pub const ENTER: Key = Key::plain(Code::Enter);
    pub const ESC: Key = Key::plain(Code::Esc);
    pub const SPACE: Key = Key::plain(Code::Space);
    pub const TAB: Key = Key::plain(Code::Tab);
    pub const DEL: Key = Key::plain(Code::Del);
    pub const F1: Key = Key::plain(Code::F1);
    pub const F5: Key = Key::plain(Code::F5);
    /// The key the system pastes with.
    pub const PASTE: Key = Key::ctrl(Code::Letter('v'));
    /// The key the system undoes with.
    pub const UNDO: Key = Key::ctrl(Code::Letter('z'));
    /// The key the system redoes with.
    pub const REDO: Key = Key::ctrl(Code::Letter('z')).shift();
    pub const CTRL_SPACE: Key = Key::ctrl(Code::Space);
    pub const CTRL_F: Key = Key::ctrl(Code::Letter('f'));
    pub const CTRL_SHIFT_F: Key = Key::ctrl(Code::Letter('f')).shift();
    pub const CTRL_G: Key = Key::ctrl(Code::Letter('g'));
    pub const CTRL_I: Key = Key::ctrl(Code::Letter('i'));
    pub const CTRL_O: Key = Key::ctrl(Code::Letter('o'));
    pub const CTRL_P: Key = Key::ctrl(Code::Letter('p'));
    pub const CTRL_R: Key = Key::ctrl(Code::Letter('r'));
    pub const CTRL_SHIFT_S: Key = Key::ctrl(Code::Letter('s')).shift();
    pub const CTRL_SHIFT_X: Key = Key::ctrl(Code::Letter('x')).shift();

    /// The key of a press the window was told of, if the table can name
    /// such a key. Held with Alt, or with a letter not of the alphabet,
    /// it is none.
    pub fn of(key: &keyboard::Key, modifiers: Modifiers) -> Option<Key> {
        if modifiers.alt() {
            return None;
        }
        let code = match key.as_ref() {
            keyboard::Key::Named(Named::ArrowUp) => Code::Up,
            keyboard::Key::Named(Named::ArrowDown) => Code::Down,
            keyboard::Key::Named(Named::Enter) => Code::Enter,
            keyboard::Key::Named(Named::Escape) => Code::Esc,
            keyboard::Key::Named(Named::Space) => Code::Space,
            keyboard::Key::Named(Named::Tab) => Code::Tab,
            keyboard::Key::Named(Named::Delete) => Code::Del,
            keyboard::Key::Named(Named::F1) => Code::F1,
            keyboard::Key::Named(Named::F5) => Code::F5,
            // with Shift held a letter may come as its capital
            keyboard::Key::Character(c) => {
                let mut letters = c.chars().flat_map(char::to_lowercase);
                match (letters.next(), letters.next()) {
                    (Some(letter), None) if letter.is_ascii_alphabetic() => Code::Letter(letter),
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(Key {
            command: modifiers.command(),
            shift: modifiers.shift(),
            code,
        })
    }

    /// The key as the help and a hover write it.
    pub fn name(self) -> String {
        let command = match cfg!(target_os = "macos") {
            true => "Cmd",
            false => "Ctrl",
        };
        let code = match self.code {
            Code::Up => "Up".to_string(),
            Code::Down => "Down".to_string(),
            Code::Enter => "Enter".to_string(),
            Code::Esc => "Esc".to_string(),
            Code::Space => "Space".to_string(),
            Code::Tab => "Tab".to_string(),
            Code::Del => "Del".to_string(),
            Code::F1 => "F1".to_string(),
            Code::F5 => "F5".to_string(),
            Code::Letter(letter) => letter.to_ascii_uppercase().to_string(),
        };
        let held = [(self.command, command), (self.shift, "Shift")];
        let held = held
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name);
        held.chain([code.as_str()]).collect::<Vec<_>>().join("+")
    }
}

/// What triggers an action besides its control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    /// A key: a press of it is looked up in the table.
    Key(Key),
    /// Enter in the field of the action. The field sends the action
    /// itself, so that Enter means it in that field alone.
    Submit,
    /// A second click on a row soon after the first.
    DoubleClick,
    /// A click on a row with Shift held.
    ShiftClick,
    /// A row moved with the pointer held down on it.
    Drag,
}

impl Input {
    /// The input as the help writes it.
    pub fn name(self) -> String {
        match self {
            Input::Key(key) => key.name(),
            Input::Submit => Key::ENTER.name(),
            Input::DoubleClick => "Double click".to_string(),
            Input::ShiftClick => "Shift+Click".to_string(),
            Input::Drag => "Drag".to_string(),
        }
    }
}

/// A part of the window, as the help lists it: a pane, or what lies on the
/// window once it is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Settings,
    Chat,
    Library,
    SearchLibrary,
    RecentlyAdded,
    SavedPlaylists,
    Users,
    Playlist,
    SearchPlaylist,
    FullName,
    Help,
}

impl Section {
    /// Every section, in the order the help lists them.
    pub const ALL: &'static [Section] = &[
        S::Settings,
        S::Chat,
        S::Library,
        S::SearchLibrary,
        S::RecentlyAdded,
        S::SavedPlaylists,
        S::Users,
        S::Playlist,
        S::SearchPlaylist,
        S::FullName,
        S::Help,
    ];

    /// What the help calls the section: the title of the pane, or the
    /// action that opens it.
    pub const fn title(self) -> &'static str {
        match self {
            Section::Settings => Action::OpenSettings.title(),
            Section::Chat => Pane::Chat.title(),
            Section::Library => Pane::Library.title(),
            Section::SearchLibrary => Search::Library.opens().title(),
            Section::RecentlyAdded => Search::Recent.opens().title(),
            Section::SavedPlaylists => Search::Saved.opens().title(),
            Section::Users => Pane::Users.title(),
            Section::Playlist => Pane::Playlist.title(),
            Section::SearchPlaylist => Search::Playlist.opens().title(),
            Section::FullName => Action::ShowFullName.label(),
            Section::Help => Action::OpenHelp.title(),
        }
    }

    /// Where the user is while the keys of the section hold.
    pub const fn place(self) -> Place {
        match self {
            Section::Settings => Place::Settings,
            Section::Chat | Section::Library | Section::Users | Section::Playlist => Place::Window,
            Section::SearchLibrary => Place::Search(Search::Library),
            Section::RecentlyAdded => Place::Search(Search::Recent),
            Section::SavedPlaylists => Place::Search(Search::Saved),
            Section::SearchPlaylist => Place::Search(Search::Playlist),
            Section::FullName => Place::FullName,
            Section::Help => Place::Help,
        }
    }

    /// The bindings of the section, in the order of the table.
    pub fn bindings(self) -> impl Iterator<Item = &'static Binding> {
        BINDINGS
            .iter()
            .filter(move |binding| binding.section == self)
    }
}

/// An action the window offers in a section, and what triggers it there
/// besides its control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub section: Section,
    /// Any of these triggers the action. With none, its control alone
    /// does: a button, a switch or a list to pick from, named as the
    /// action is.
    pub inputs: &'static [Input],
    pub action: Action,
}

impl Binding {
    /// Its inputs as the help writes them.
    pub fn input_names(&self, separator: &str) -> String {
        let names: Vec<String> = self.inputs.iter().map(|input| input.name()).collect();
        names.join(separator)
    }

    /// Where its keys hold: where the section is, but for an action that
    /// opens the section, which is pressed from the window.
    pub const fn place(&self) -> Place {
        match self.action {
            A::OpenSettings | A::OpenHelp => Place::Window,
            _ => self.section.place(),
        }
    }
}

/// The keys that trigger `action` in `place`, where its control is, as a
/// hover over the control says them: none for an action only its control
/// or the mouse triggers.
pub fn keys_in(action: Action, place: Place) -> Option<String> {
    let names: Vec<String> = BINDINGS
        .iter()
        .filter(|binding| binding.action == action && binding.place() == place)
        .flat_map(|binding| binding.inputs)
        .filter(|input| matches!(input, Input::Key(_) | Input::Submit))
        .map(|input| input.name())
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// An action that its control triggers, and nothing else.
const fn control(section: Section, action: Action) -> Binding {
    also(section, &[], action)
}

/// An action that `inputs` trigger, whether it has a control or not.
const fn also(section: Section, inputs: &'static [Input], action: Action) -> Binding {
    Binding {
        section,
        inputs,
        action,
    }
}

const UP: Input = I::Key(Key::UP);
const DOWN: Input = I::Key(Key::DOWN);
const SHIFT_UP: Input = I::Key(Key::SHIFT_UP);
const SHIFT_DOWN: Input = I::Key(Key::SHIFT_DOWN);
const ENTER: Input = I::Key(Key::ENTER);
const ESC: Input = I::Key(Key::ESC);
const SPACE: Input = I::Key(Key::SPACE);
const TAB: Input = I::Key(Key::TAB);
const DEL: Input = I::Key(Key::DEL);
const PASTE: Input = I::Key(Key::PASTE);
const UNDO: Input = I::Key(Key::UNDO);
const REDO: Input = I::Key(Key::REDO);
/// What shows the name under the cursor in full, where a list cuts it.
const FULL_NAME: Input = I::Key(Key::CTRL_I);

/// What sets ready: Space, and Space held with Ctrl, which holds while a
/// field has the keyboard. Not on macOS, where Cmd with Space is the
/// system's: there the switch is the control while a field is typed into.
const READY: &[Input] = if cfg!(target_os = "macos") {
    &[SPACE]
} else {
    &[SPACE, I::Key(Key::CTRL_SPACE)]
};

/// Every binding. Rows of a section are in the order the help lists them.
pub const BINDINGS: &[Binding] = &[
    // the settings: Enter is the action of the field it is pressed in
    also(S::Settings, &[I::Key(Key::CTRL_P)], A::OpenSettings),
    also(S::Settings, &[I::Submit], A::JoinRoom),
    also(S::Settings, &[I::Submit], A::SetRelay),
    also(S::Settings, &[I::Submit], A::SetPort),
    control(S::Settings, A::Confirm),
    control(S::Settings, A::SetJoinOnStart),
    control(S::Settings, A::SetKeepSharing),
    control(S::Settings, A::ChooseTheme),
    control(S::Settings, A::RestoreDefaults),
    control(S::Settings, A::OpenLibraryFolders),
    also(S::Settings, &[I::Submit], A::AddLibraryFolder),
    control(S::Settings, A::BrowseFolders),
    // in the field of the folders, which has no control of its own for it
    also(S::Settings, &[TAB], A::Complete),
    control(S::Settings, A::RemoveLibraryFolder),
    also(S::Settings, &[ESC], A::Back),
    // the chat
    also(S::Chat, &[I::Submit], A::SendMessage),
    // the library
    also(S::Library, &[I::Key(Key::F5)], A::RescanLibrary),
    also(S::Library, &[I::Key(Key::F5)], A::StopScan),
    also(S::Library, &[I::Key(Key::CTRL_F)], A::SearchLibrary),
    also(S::Library, &[I::Key(Key::CTRL_R)], A::ShowRecentlyAdded),
    also(S::Library, &[I::Key(Key::CTRL_O)], A::OpenSavedPlaylists),
    // searching the library
    also(S::SearchLibrary, &[ENTER, I::DoubleClick], A::AddToPlaylist),
    also(
        S::SearchLibrary,
        &[SHIFT_DOWN, I::ShiftClick],
        A::ExtendDown,
    ),
    also(S::SearchLibrary, &[SHIFT_UP, I::ShiftClick], A::ExtendUp),
    also(S::SearchLibrary, &[UP], A::MoveUp),
    also(S::SearchLibrary, &[DOWN], A::MoveDown),
    also(S::SearchLibrary, &[FULL_NAME], A::ShowFullName),
    also(S::SearchLibrary, &[ESC], A::Back),
    // the recently added videos
    control(S::RecentlyAdded, A::ChooseTimespan),
    also(S::RecentlyAdded, &[ENTER, I::DoubleClick], A::AddToPlaylist),
    also(
        S::RecentlyAdded,
        &[SHIFT_DOWN, I::ShiftClick],
        A::ExtendDown,
    ),
    also(S::RecentlyAdded, &[SHIFT_UP, I::ShiftClick], A::ExtendUp),
    also(S::RecentlyAdded, &[UP], A::MoveUp),
    also(S::RecentlyAdded, &[DOWN], A::MoveDown),
    also(S::RecentlyAdded, &[FULL_NAME], A::ShowFullName),
    also(S::RecentlyAdded, &[ESC], A::Back),
    // the saved playlists: one is added, whole
    also(
        S::SavedPlaylists,
        &[ENTER, I::DoubleClick],
        A::AddToPlaylist,
    ),
    also(S::SavedPlaylists, &[UP], A::MoveUp),
    also(S::SavedPlaylists, &[DOWN], A::MoveDown),
    also(S::SavedPlaylists, &[FULL_NAME], A::ShowFullName),
    also(S::SavedPlaylists, &[ESC], A::Back),
    // the users
    also(S::Users, READY, A::SetReady),
    // the playlist, and below it what is done about the playing video
    also(S::Playlist, &[I::DoubleClick], A::Play),
    also(S::Playlist, &[DEL], A::Remove),
    also(S::Playlist, &[I::Drag], A::Move),
    also(S::Playlist, &[SHIFT_DOWN, I::ShiftClick], A::ExtendDown),
    also(S::Playlist, &[SHIFT_UP, I::ShiftClick], A::ExtendUp),
    also(S::Playlist, &[PASTE], A::AddFromClipboard),
    also(S::Playlist, &[UP], A::MoveUp),
    also(S::Playlist, &[DOWN], A::MoveDown),
    also(S::Playlist, &[FULL_NAME], A::ShowFullName),
    also(S::Playlist, &[I::Key(Key::CTRL_SHIFT_F)], A::SearchPlaylist),
    also(S::Playlist, &[I::Key(Key::CTRL_G)], A::GoToPlaying),
    also(S::Playlist, &[UNDO], A::UndoPlaylistChange),
    also(S::Playlist, &[REDO], A::RedoPlaylistChange),
    also(S::Playlist, &[I::Key(Key::CTRL_SHIFT_S)], A::ShareVideo),
    also(S::Playlist, &[I::Key(Key::CTRL_SHIFT_S)], A::StopSharing),
    also(S::Playlist, &[I::Key(Key::CTRL_SHIFT_X)], A::StreamFromUser),
    // searching the playlist: it goes to one video
    also(S::SearchPlaylist, &[ENTER, I::DoubleClick], A::GoToVideo),
    also(S::SearchPlaylist, &[UP], A::MoveUp),
    also(S::SearchPlaylist, &[DOWN], A::MoveDown),
    also(S::SearchPlaylist, &[FULL_NAME], A::ShowFullName),
    also(S::SearchPlaylist, &[ESC], A::Back),
    // a name shown in full: left by Esc and by the key that shows it
    also(S::FullName, &[ESC, FULL_NAME], A::Back),
    // the help
    also(S::Help, &[I::Key(Key::F1)], A::OpenHelp),
    // a field, which has the keyboard while the help is open
    control(S::Help, A::FilterHelp),
    also(S::Help, &[ESC], A::Back),
];

/// What `key` triggers in `place`, of the actions the window `offers`
/// there: of two that share a key, the one its control shows.
pub fn lookup(place: Place, key: Key, offers: impl Fn(Action) -> bool) -> Option<Action> {
    BINDINGS
        .iter()
        .filter(|binding| binding.place() == place)
        .filter(|binding| binding.inputs.contains(&Input::Key(key)))
        .map(|binding| binding.action)
        .find(|action| offers(*action))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use niketsu_core::ui::Scope;

    use super::*;

    const PLACES: [Place; 9] = [
        Place::Window,
        Place::Settings,
        Place::Search(Search::Library),
        Place::Search(Search::Playlist),
        Place::Search(Search::Recent),
        Place::Search(Search::Saved),
        Place::VideoMenu,
        Place::FullName,
        Place::Help,
    ];

    /// Actions that share a key, of which the window offers one at a time
    /// (`ViewModel::offers`): its control shows the one there is.
    const ONE_AT_A_TIME: &[[Action; 2]] = &[
        [A::ShareVideo, A::StopSharing],
        [A::RescanLibrary, A::StopScan],
    ];

    /// Every action offered: the key of two that share one is the first's.
    fn all(_: Action) -> bool {
        true
    }

    #[test]
    fn z_held_with_ctrl_undoes_and_with_shift_as_well_redoes() {
        let z = |c: &str, modifiers| Key::of(&keyboard::Key::Character(c.into()), modifiers);
        let ctrl = Modifiers::COMMAND;
        assert_eq!(z("z", ctrl), Some(Key::UNDO));
        assert_eq!(z("Z", ctrl | Modifiers::SHIFT), Some(Key::REDO));
        assert_eq!(z("z", ctrl | Modifiers::SHIFT), Some(Key::REDO));
        let typed = z("z", Modifiers::empty()).expect("a letter");
        assert_eq!(lookup(Place::Window, typed, all), None, "a z typed");
    }

    #[test]
    fn no_key_is_bound_twice_in_a_place() {
        // of two actions offered one at a time, the second's key is the first's
        let second = |action: Action| ONE_AT_A_TIME.iter().any(|pair| pair[1] == action);
        for place in PLACES {
            let mut bound = HashSet::new();
            let bindings = BINDINGS
                .iter()
                .filter(|binding| binding.place() == place && !second(binding.action));
            for input in bindings.flat_map(|binding| binding.inputs) {
                if let Input::Key(key) = input {
                    assert!(bound.insert(key), "{key:?} is bound twice in {place:?}");
                }
            }
        }
    }

    #[test]
    fn actions_offered_one_at_a_time_share_their_keys() {
        for [first, second] in ONE_AT_A_TIME {
            assert!(keys_in(*first, Place::Window).is_some(), "{first:?}");
            assert_eq!(
                keys_in(*first, Place::Window),
                keys_in(*second, Place::Window)
            );
        }
        let sharing = |sharing: bool| {
            move |action| match action {
                Action::ShareVideo => !sharing,
                Action::StopSharing => sharing,
                _ => true,
            }
        };
        let key = Key::CTRL_SHIFT_S;
        assert_eq!(
            lookup(Place::Window, key, sharing(false)),
            Some(Action::ShareVideo)
        );
        assert_eq!(
            lookup(Place::Window, key, sharing(true)),
            Some(Action::StopSharing)
        );
    }

    /// Every button of the main window has a key, and the keys that open
    /// the settings and the help are pressed from the window.
    #[test]
    fn every_button_of_the_window_has_a_key() {
        let buttons = [
            Action::OpenSettings,
            Action::OpenHelp,
            Action::SearchLibrary,
            Action::SearchPlaylist,
            Action::ShowRecentlyAdded,
            Action::OpenSavedPlaylists,
            Action::GoToPlaying,
            Action::RescanLibrary,
            Action::SetReady,
            Action::ShareVideo,
            Action::StopSharing,
            Action::StreamFromUser,
            Action::UndoPlaylistChange,
            Action::RedoPlaylistChange,
            Action::SendMessage,
        ];
        for action in buttons {
            assert!(
                keys_in(action, Place::Window).is_some(),
                "{action:?} has no key"
            );
        }
        assert_eq!(lookup(Place::Window, Key::F1, all), Some(Action::OpenHelp));
        assert_eq!(
            lookup(Place::Window, Key::CTRL_P, all),
            Some(Action::OpenSettings)
        );
        assert_eq!(lookup(Place::Settings, Key::CTRL_P, all), None);
    }

    #[test]
    fn ready_has_no_key_of_the_system_on_macos() {
        let keys = if cfg!(target_os = "macos") {
            "Space"
        } else {
            "Space, Ctrl+Space"
        };
        assert_eq!(
            keys_in(Action::SetReady, Place::Window).as_deref(),
            Some(keys)
        );
    }

    /// A key's name is written from what is held and pressed: what the
    /// help and a hover say is the key that works.
    #[test]
    fn a_key_is_named_by_what_is_held_and_pressed() {
        let ctrl = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        assert_eq!(Key::CTRL_SHIFT_F.name(), format!("{ctrl}+Shift+F"));
        assert_eq!(Key::CTRL_P.name(), format!("{ctrl}+P"));
        assert_eq!(Key::SHIFT_DOWN.name(), "Shift+Down");
        assert_eq!(Key::F5.name(), "F5");
        let pressed = Key::of(
            &keyboard::Key::Character("F".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
        );
        assert_eq!(pressed.map(Key::name), Some(Key::CTRL_SHIFT_F.name()));
    }

    #[test]
    fn a_key_held_with_ctrl_is_the_key_of_the_table() {
        let c = |c: &str, modifiers| Key::of(&keyboard::Key::Character(c.into()), modifiers);
        let ctrl = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        assert_eq!(c("f", ctrl), Some(Key::CTRL_F));
        assert_eq!(c("F", ctrl | shift), Some(Key::CTRL_SHIFT_F));
        assert_eq!(c("p", ctrl), Some(Key::CTRL_P));
        assert_eq!(c(",", ctrl), None, "a field types it");
        assert_eq!(c("S", ctrl | shift), Some(Key::CTRL_SHIFT_S));
        let unbound = |key: Option<Key>| lookup(Place::Window, key.expect("a key"), all);
        assert_eq!(unbound(c("s", ctrl)), None, "nothing saves");
        assert_eq!(unbound(c("f", Modifiers::empty())), None, "an f typed");
        let named = |key: Named, modifiers| Key::of(&keyboard::Key::Named(key), modifiers);
        assert_eq!(named(Named::Space, ctrl), Some(Key::CTRL_SPACE));
        assert_eq!(named(Named::F1, Modifiers::empty()), Some(Key::F1));
        assert_eq!(named(Named::F5, Modifiers::empty()), Some(Key::F5));
    }

    /// A control of the main window has a key, which its hover says: no
    /// row of the window's sections is triggered by its control alone.
    /// The modals have Esc, and their controls are pressed with the mouse.
    #[test]
    fn nothing_in_the_window_is_triggered_by_its_control_alone() {
        for binding in BINDINGS.iter().filter(|b| b.place() == Place::Window) {
            assert!(!binding.inputs.is_empty(), "{binding:?} has no key");
        }
    }

    /// A hover over Back in a modal names its key once, and for a name
    /// shown in full the key that shows it as well.
    #[test]
    fn a_hover_names_the_keys_of_its_place() {
        let esc = Key::ESC.name();
        for place in PLACES.into_iter().filter(|place| *place != Place::Window) {
            let keys = match place {
                Place::FullName => format!("{esc}, {}", Key::CTRL_I.name()),
                _ => esc.clone(),
            };
            if let Some(said) = keys_in(Action::Back, place) {
                assert_eq!(said, keys, "{place:?}");
            }
        }
    }

    /// A name is shown in full from every list that cuts it, by one key,
    /// and that key leaves it again.
    #[test]
    fn one_key_shows_a_name_in_full_and_leaves_it() {
        let lists = [
            Place::Window,
            Place::Search(Search::Library),
            Place::Search(Search::Playlist),
            Place::Search(Search::Recent),
            Place::Search(Search::Saved),
        ];
        for place in lists {
            let shows = lookup(place, Key::CTRL_I, all);
            assert_eq!(shows, Some(Action::ShowFullName), "{place:?}");
        }
        let i = Key::of(&keyboard::Key::Character("i".into()), Modifiers::COMMAND);
        assert_eq!(i, Some(Key::CTRL_I));
        let leaves = lookup(Place::FullName, Key::CTRL_I, all);
        assert_eq!(leaves, Some(Action::Back));
    }

    #[test]
    fn every_action_of_the_core_set_is_listed() {
        for action in Action::ALL {
            let offered = action.scope() == Scope::CoreSet;
            let listed = BINDINGS.iter().any(|binding| binding.action == *action);
            assert!(listed || !offered, "{action:?} is listed in no section");
        }
    }

    #[test]
    fn nothing_the_window_leaves_to_the_tui_is_listed() {
        for binding in BINDINGS {
            assert_ne!(binding.action.scope(), Scope::Ratatui, "{binding:?}");
        }
    }

    #[test]
    fn every_section_lists_something_and_is_listed_once() {
        let mut listed = HashSet::new();
        for section in Section::ALL {
            assert!(listed.insert(section), "{section:?} is listed twice");
            assert!(section.bindings().next().is_some(), "{section:?} is empty");
        }
        for binding in BINDINGS {
            assert!(listed.contains(&binding.section), "{binding:?}");
        }
    }

    #[test]
    fn the_rows_of_a_section_lie_together() {
        let mut sections: Vec<Section> = BINDINGS.iter().map(|binding| binding.section).collect();
        sections.dedup();
        assert_eq!(sections, Section::ALL);
    }

    #[test]
    fn what_lies_on_the_window_is_left_by_esc() {
        for section in Section::ALL {
            let place = section.place();
            let leaves = lookup(place, Key::ESC, all) == Some(Action::Back);
            assert_eq!(leaves, place != Place::Window, "{section:?}");
        }
    }

    #[test]
    fn every_input_has_a_name_of_its_own_but_enter_in_a_field() {
        let mut names = HashSet::new();
        let inputs: HashSet<Input> = BINDINGS
            .iter()
            .flat_map(|binding| binding.inputs)
            .copied()
            .collect();
        for input in inputs {
            let name = input.name();
            assert!(!name.trim().is_empty(), "{input:?} has no name");
            // Enter reads the same in a field and outside of one
            let own = names.insert(name) || input == Input::Submit || input == ENTER;
            assert!(own, "{input:?} shares its name");
        }
    }

    #[test]
    fn a_key_of_the_window_is_the_key_of_the_table() {
        let named = |key: Named, modifiers| Key::of(&keyboard::Key::Named(key), modifiers);
        let none = Modifiers::empty();
        assert_eq!(named(Named::ArrowUp, none), Some(Key::UP));
        assert_eq!(named(Named::ArrowDown, none), Some(Key::DOWN));
        assert_eq!(
            named(Named::ArrowDown, Modifiers::SHIFT),
            Some(Key::SHIFT_DOWN)
        );
        assert_eq!(named(Named::Enter, none), Some(Key::ENTER));
        assert_eq!(named(Named::Escape, none), Some(Key::ESC));
        assert_eq!(named(Named::Space, none), Some(Key::SPACE));
        assert_eq!(named(Named::Delete, none), Some(Key::DEL));
        // with a modifier it is another key, and no row removes by it
        assert_ne!(named(Named::Delete, Modifiers::SHIFT), Some(Key::DEL));
        assert_eq!(named(Named::Tab, none), Some(Key::TAB));
        assert_ne!(named(Named::Tab, Modifiers::SHIFT), Some(Key::TAB));

        let v = keyboard::Key::Character("v".into());
        assert_eq!(Key::of(&v, Modifiers::COMMAND), Some(Key::PASTE));
        assert_ne!(Key::of(&v, none), Some(Key::PASTE));
    }

    #[test]
    fn a_key_means_what_its_place_binds_it_to() {
        assert_eq!(
            lookup(Place::Window, Key::SPACE, all),
            Some(Action::SetReady)
        );
        assert_eq!(lookup(Place::Window, Key::DEL, all), Some(Action::Remove));
        assert_eq!(lookup(Place::Settings, Key::SPACE, all), None);
        // Enter in the settings is the action of a field, not of the place
        assert_eq!(lookup(Place::Settings, Key::ENTER, all), None);
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::ENTER, all),
            Some(Action::GoToVideo)
        );
        // the playlist goes to one video, and one saved playlist is added
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::SHIFT_DOWN, all),
            None
        );
        assert_eq!(
            lookup(Place::Search(Search::Saved), Key::SHIFT_DOWN, all),
            None
        );
        assert_eq!(
            lookup(Place::Search(Search::Recent), Key::SHIFT_DOWN, all),
            Some(Action::ExtendDown)
        );
    }
}
