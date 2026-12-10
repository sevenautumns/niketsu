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

/// A key the window answers to, wherever in a place the user is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    /// Down, held with Shift.
    ShiftDown,
    Enter,
    Esc,
    Space,
    Tab,
    Del,
    /// The key the system pastes with: V, held with Ctrl or with Cmd.
    Paste,
    /// The key the system undoes with: Z, held with Ctrl or with Cmd.
    Undo,
    /// The key the system redoes with: Z, held with Shift and with Ctrl or
    /// Cmd.
    Redo,
    F1,
    F5,
    /// The keys below are held with Ctrl, or with Cmd on macOS, so that a
    /// field that has the keyboard leaves them to the window. A field types
    /// what a key held with Ctrl writes as a character, so none of them is
    /// a comma or a space but Ctrl+Space, which writes none.
    CtrlP,
    CtrlSpace,
    CtrlF,
    CtrlShiftF,
    CtrlG,
    CtrlO,
    CtrlR,
    CtrlShiftS,
    CtrlShiftX,
}

impl Key {
    /// Every key the table can name.
    pub const ALL: &'static [Key] = &[
        Key::Up,
        Key::Down,
        Key::ShiftDown,
        Key::Enter,
        Key::Esc,
        Key::Space,
        Key::Tab,
        Key::Del,
        Key::Paste,
        Key::Undo,
        Key::Redo,
        Key::F1,
        Key::F5,
        Key::CtrlP,
        Key::CtrlSpace,
        Key::CtrlF,
        Key::CtrlShiftF,
        Key::CtrlG,
        Key::CtrlO,
        Key::CtrlR,
        Key::CtrlShiftS,
        Key::CtrlShiftX,
    ];

    /// The key of a press the window was told of, if the table can name it.
    pub fn of(key: &keyboard::Key, modifiers: Modifiers) -> Option<Key> {
        let command = modifiers.command();
        let shift = modifiers.shift();
        let key = match key.as_ref() {
            keyboard::Key::Named(Named::ArrowUp) => Key::Up,
            keyboard::Key::Named(Named::ArrowDown) if shift => Key::ShiftDown,
            keyboard::Key::Named(Named::ArrowDown) => Key::Down,
            keyboard::Key::Named(Named::Enter) => Key::Enter,
            keyboard::Key::Named(Named::Escape) => Key::Esc,
            keyboard::Key::Named(Named::Space) if command => Key::CtrlSpace,
            keyboard::Key::Named(Named::Space) => Key::Space,
            keyboard::Key::Named(Named::Tab) if modifiers.is_empty() => Key::Tab,
            keyboard::Key::Named(Named::Delete) if modifiers.is_empty() => Key::Del,
            keyboard::Key::Named(Named::F1) if modifiers.is_empty() => Key::F1,
            keyboard::Key::Named(Named::F5) if modifiers.is_empty() => Key::F5,
            // with Shift held a letter may come as its capital
            keyboard::Key::Character(c) if command => match (c.to_lowercase().as_str(), shift) {
                ("v", false) => Key::Paste,
                ("z", false) => Key::Undo,
                ("z", true) => Key::Redo,
                ("p", false) => Key::CtrlP,
                ("f", false) => Key::CtrlF,
                ("f", true) => Key::CtrlShiftF,
                ("g", false) => Key::CtrlG,
                ("o", false) => Key::CtrlO,
                ("r", false) => Key::CtrlR,
                ("s", true) => Key::CtrlShiftS,
                ("x", true) => Key::CtrlShiftX,
                _ => return None,
            },
            _ => return None,
        };
        Some(key)
    }

    /// The key as the help writes it.
    pub const fn name(self) -> &'static str {
        const MAC: bool = cfg!(target_os = "macos");
        match self {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::ShiftDown => "Shift+Down",
            Key::Enter => "Enter",
            Key::Esc => "Esc",
            Key::Space => "Space",
            Key::Tab => "Tab",
            Key::Del => "Del",
            Key::F1 => "F1",
            Key::F5 => "F5",
            Key::Paste if MAC => "Cmd+V",
            Key::Paste => "Ctrl+V",
            Key::Undo if MAC => "Cmd+Z",
            Key::Undo => "Ctrl+Z",
            Key::Redo if MAC => "Cmd+Shift+Z",
            Key::Redo => "Ctrl+Shift+Z",
            Key::CtrlP if MAC => "Cmd+P",
            Key::CtrlP => "Ctrl+P",
            Key::CtrlSpace if MAC => "Cmd+Space",
            Key::CtrlSpace => "Ctrl+Space",
            Key::CtrlF if MAC => "Cmd+F",
            Key::CtrlF => "Ctrl+F",
            Key::CtrlShiftF if MAC => "Cmd+Shift+F",
            Key::CtrlShiftF => "Ctrl+Shift+F",
            Key::CtrlG if MAC => "Cmd+G",
            Key::CtrlG => "Ctrl+G",
            Key::CtrlO if MAC => "Cmd+O",
            Key::CtrlO => "Ctrl+O",
            Key::CtrlR if MAC => "Cmd+R",
            Key::CtrlR => "Ctrl+R",
            Key::CtrlShiftS if MAC => "Cmd+Shift+S",
            Key::CtrlShiftS => "Ctrl+Shift+S",
            Key::CtrlShiftX if MAC => "Cmd+Shift+X",
            Key::CtrlShiftX => "Ctrl+Shift+X",
        }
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
    pub const fn name(self) -> &'static str {
        match self {
            Input::Key(key) => key.name(),
            Input::Submit => Key::Enter.name(),
            Input::DoubleClick => "Double click",
            Input::ShiftClick => "Shift+Click",
            Input::Drag => "Drag",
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
        let names: Vec<&str> = self.inputs.iter().map(|input| input.name()).collect();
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

/// The keys that trigger `action` from its control's place, as a hover
/// over the control says them: none for an action only its control or the
/// mouse triggers.
pub fn keys_of(action: Action) -> Option<String> {
    let names: Vec<&str> = BINDINGS
        .iter()
        .filter(|binding| binding.action == action)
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

const UP: Input = I::Key(Key::Up);
const DOWN: Input = I::Key(Key::Down);
const SHIFT_DOWN: Input = I::Key(Key::ShiftDown);
const ENTER: Input = I::Key(Key::Enter);
const ESC: Input = I::Key(Key::Esc);
const SPACE: Input = I::Key(Key::Space);
const TAB: Input = I::Key(Key::Tab);
const DEL: Input = I::Key(Key::Del);
const PASTE: Input = I::Key(Key::Paste);
const UNDO: Input = I::Key(Key::Undo);
const REDO: Input = I::Key(Key::Redo);

/// Every binding. Rows of a section are in the order the help lists them.
pub const BINDINGS: &[Binding] = &[
    // the settings: Enter is the action of the field it is pressed in
    also(S::Settings, &[I::Key(Key::CtrlP)], A::OpenSettings),
    also(S::Settings, &[I::Submit], A::JoinRoom),
    also(S::Settings, &[I::Submit], A::SetRelay),
    also(S::Settings, &[I::Submit], A::SetPort),
    control(S::Settings, A::SetJoinOnStart),
    control(S::Settings, A::SetKeepSharing),
    control(S::Settings, A::ChooseTheme),
    control(S::Settings, A::RestoreDefaults),
    control(S::Settings, A::OpenLibraryFolders),
    also(S::Settings, &[I::Submit], A::AddLibraryFolder),
    // in the field of the folders, which has no control of its own for it
    also(S::Settings, &[TAB], A::Complete),
    control(S::Settings, A::RemoveLibraryFolder),
    also(S::Settings, &[ESC], A::Back),
    // the chat
    also(S::Chat, &[I::Submit], A::SendMessage),
    // the library
    also(S::Library, &[I::Key(Key::F5)], A::RescanLibrary),
    control(S::Library, A::StopScan),
    also(S::Library, &[I::Key(Key::CtrlF)], A::SearchLibrary),
    also(S::Library, &[I::Key(Key::CtrlR)], A::ShowRecentlyAdded),
    also(S::Library, &[I::Key(Key::CtrlO)], A::OpenSavedPlaylists),
    // searching the library
    also(S::SearchLibrary, &[ENTER, I::DoubleClick], A::AddToPlaylist),
    also(
        S::SearchLibrary,
        &[SHIFT_DOWN, I::ShiftClick],
        A::ExtendSelection,
    ),
    also(S::SearchLibrary, &[UP], A::MoveUp),
    also(S::SearchLibrary, &[DOWN], A::MoveDown),
    also(S::SearchLibrary, &[ESC], A::Back),
    // the recently added videos
    control(S::RecentlyAdded, A::ChooseTimespan),
    also(S::RecentlyAdded, &[ENTER, I::DoubleClick], A::AddToPlaylist),
    also(
        S::RecentlyAdded,
        &[SHIFT_DOWN, I::ShiftClick],
        A::ExtendSelection,
    ),
    also(S::RecentlyAdded, &[UP], A::MoveUp),
    also(S::RecentlyAdded, &[DOWN], A::MoveDown),
    also(S::RecentlyAdded, &[ESC], A::Back),
    // the saved playlists: one is added, whole
    also(
        S::SavedPlaylists,
        &[ENTER, I::DoubleClick],
        A::AddToPlaylist,
    ),
    also(S::SavedPlaylists, &[UP], A::MoveUp),
    also(S::SavedPlaylists, &[DOWN], A::MoveDown),
    also(S::SavedPlaylists, &[ESC], A::Back),
    // the users
    also(S::Users, &[SPACE, I::Key(Key::CtrlSpace)], A::SetReady),
    // the playlist, and below it what is done about the playing video
    also(S::Playlist, &[I::DoubleClick], A::Play),
    also(S::Playlist, &[DEL], A::Remove),
    also(S::Playlist, &[I::Drag], A::Move),
    also(
        S::Playlist,
        &[SHIFT_DOWN, I::ShiftClick],
        A::ExtendSelection,
    ),
    also(S::Playlist, &[PASTE], A::AddFromClipboard),
    also(S::Playlist, &[UP], A::MoveUp),
    also(S::Playlist, &[DOWN], A::MoveDown),
    also(S::Playlist, &[I::Key(Key::CtrlShiftF)], A::SearchPlaylist),
    also(S::Playlist, &[I::Key(Key::CtrlG)], A::GoToPlaying),
    also(S::Playlist, &[UNDO], A::UndoPlaylistChange),
    also(S::Playlist, &[REDO], A::RedoPlaylistChange),
    also(S::Playlist, &[I::Key(Key::CtrlShiftS)], A::ShareVideo),
    also(S::Playlist, &[I::Key(Key::CtrlShiftS)], A::StopSharing),
    also(S::Playlist, &[I::Key(Key::CtrlShiftX)], A::StreamFromUser),
    // searching the playlist: it goes to one video
    also(S::SearchPlaylist, &[ENTER, I::DoubleClick], A::GoToVideo),
    also(S::SearchPlaylist, &[UP], A::MoveUp),
    also(S::SearchPlaylist, &[DOWN], A::MoveDown),
    also(S::SearchPlaylist, &[ESC], A::Back),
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

    const PLACES: [Place; 8] = [
        Place::Window,
        Place::Settings,
        Place::Search(Search::Library),
        Place::Search(Search::Playlist),
        Place::Search(Search::Recent),
        Place::Search(Search::Saved),
        Place::VideoMenu,
        Place::Help,
    ];

    /// Actions that share a key, of which the window offers one at a time
    /// (`ViewModel::offers`): its control shows the one there is.
    const ONE_AT_A_TIME: &[[Action; 2]] = &[[A::ShareVideo, A::StopSharing]];

    /// Every action offered: the key of two that share one is the first's.
    fn all(_: Action) -> bool {
        true
    }

    #[test]
    fn z_held_with_ctrl_undoes_and_with_shift_as_well_redoes() {
        let z = |c: &str, modifiers| Key::of(&keyboard::Key::Character(c.into()), modifiers);
        let ctrl = Modifiers::COMMAND;
        assert_eq!(z("z", ctrl), Some(Key::Undo));
        assert_eq!(z("Z", ctrl | Modifiers::SHIFT), Some(Key::Redo));
        assert_eq!(z("z", ctrl | Modifiers::SHIFT), Some(Key::Redo));
        assert_eq!(z("z", Modifiers::empty()), None, "a z typed");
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
            assert!(keys_of(*first).is_some(), "{first:?}");
            assert_eq!(keys_of(*first), keys_of(*second));
        }
        let sharing = |sharing: bool| {
            move |action| match action {
                Action::ShareVideo => !sharing,
                Action::StopSharing => sharing,
                _ => true,
            }
        };
        let key = Key::CtrlShiftS;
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
            assert!(keys_of(action).is_some(), "{action:?} has no key");
        }
        assert_eq!(lookup(Place::Window, Key::F1, all), Some(Action::OpenHelp));
        assert_eq!(
            lookup(Place::Window, Key::CtrlP, all),
            Some(Action::OpenSettings)
        );
        assert_eq!(lookup(Place::Settings, Key::CtrlP, all), None);
    }

    #[test]
    fn a_key_held_with_ctrl_is_the_key_of_the_table() {
        let c = |c: &str, modifiers| Key::of(&keyboard::Key::Character(c.into()), modifiers);
        let ctrl = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        assert_eq!(c("f", ctrl), Some(Key::CtrlF));
        assert_eq!(c("F", ctrl | shift), Some(Key::CtrlShiftF));
        assert_eq!(c("p", ctrl), Some(Key::CtrlP));
        assert_eq!(c(",", ctrl), None, "a field types it");
        assert_eq!(c("S", ctrl | shift), Some(Key::CtrlShiftS));
        assert_eq!(c("s", ctrl), None, "nothing saves");
        assert_eq!(c("f", Modifiers::empty()), None, "an f typed");
        let named = |key: Named, modifiers| Key::of(&keyboard::Key::Named(key), modifiers);
        assert_eq!(named(Named::Space, ctrl), Some(Key::CtrlSpace));
        assert_eq!(named(Named::F1, Modifiers::empty()), Some(Key::F1));
        assert_eq!(named(Named::F5, Modifiers::empty()), Some(Key::F5));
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
            let leaves = lookup(place, Key::Esc, all) == Some(Action::Back);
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
        for key in Key::ALL {
            let bound = BINDINGS
                .iter()
                .any(|binding| binding.inputs.contains(&Input::Key(*key)));
            assert!(bound, "{key:?} is bound nowhere");
        }
    }

    #[test]
    fn a_key_of_the_window_is_the_key_of_the_table() {
        let named = |key: Named, modifiers| Key::of(&keyboard::Key::Named(key), modifiers);
        let none = Modifiers::empty();
        assert_eq!(named(Named::ArrowUp, none), Some(Key::Up));
        assert_eq!(named(Named::ArrowDown, none), Some(Key::Down));
        assert_eq!(
            named(Named::ArrowDown, Modifiers::SHIFT),
            Some(Key::ShiftDown)
        );
        assert_eq!(named(Named::Enter, none), Some(Key::Enter));
        assert_eq!(named(Named::Escape, none), Some(Key::Esc));
        assert_eq!(named(Named::Space, none), Some(Key::Space));
        assert_eq!(named(Named::Delete, none), Some(Key::Del));
        // with a modifier it is another key, and no row removes by it
        assert_eq!(named(Named::Delete, Modifiers::SHIFT), None);
        assert_eq!(named(Named::Tab, none), Some(Key::Tab));
        assert_eq!(named(Named::Tab, Modifiers::SHIFT), None);

        let v = keyboard::Key::Character("v".into());
        assert_eq!(Key::of(&v, Modifiers::COMMAND), Some(Key::Paste));
        assert_eq!(Key::of(&v, none), None);
    }

    #[test]
    fn a_key_means_what_its_place_binds_it_to() {
        assert_eq!(
            lookup(Place::Window, Key::Space, all),
            Some(Action::SetReady)
        );
        assert_eq!(lookup(Place::Window, Key::Del, all), Some(Action::Remove));
        assert_eq!(lookup(Place::Settings, Key::Space, all), None);
        // Enter in the settings is the action of a field, not of the place
        assert_eq!(lookup(Place::Settings, Key::Enter, all), None);
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::Enter, all),
            Some(Action::GoToVideo)
        );
        // the playlist goes to one video, and one saved playlist is added
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::ShiftDown, all),
            None
        );
        assert_eq!(
            lookup(Place::Search(Search::Saved), Key::ShiftDown, all),
            None
        );
        assert_eq!(
            lookup(Place::Search(Search::Recent), Key::ShiftDown, all),
            Some(Action::ExtendSelection)
        );
    }
}
