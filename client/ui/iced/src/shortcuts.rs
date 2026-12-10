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
}

impl Key {
    /// The key of a press the window was told of, if the table can name it.
    pub fn of(key: &keyboard::Key, modifiers: Modifiers) -> Option<Key> {
        let key = match key.as_ref() {
            keyboard::Key::Named(Named::ArrowUp) => Key::Up,
            keyboard::Key::Named(Named::ArrowDown) if modifiers.shift() => Key::ShiftDown,
            keyboard::Key::Named(Named::ArrowDown) => Key::Down,
            keyboard::Key::Named(Named::Enter) => Key::Enter,
            keyboard::Key::Named(Named::Escape) => Key::Esc,
            keyboard::Key::Named(Named::Space) => Key::Space,
            keyboard::Key::Named(Named::Tab) if modifiers.is_empty() => Key::Tab,
            keyboard::Key::Named(Named::Delete) if modifiers.is_empty() => Key::Del,
            keyboard::Key::Character("v") if modifiers.command() => Key::Paste,
            keyboard::Key::Character("z" | "Z") if modifiers.command() && modifiers.shift() => {
                Key::Redo
            }
            keyboard::Key::Character("z") if modifiers.command() => Key::Undo,
            _ => return None,
        };
        Some(key)
    }

    /// The key as the help writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::ShiftDown => "Shift+Down",
            Key::Enter => "Enter",
            Key::Esc => "Esc",
            Key::Space => "Space",
            Key::Tab => "Tab",
            Key::Del => "Del",
            Key::Paste if cfg!(target_os = "macos") => "Cmd+V",
            Key::Paste => "Ctrl+V",
            Key::Undo if cfg!(target_os = "macos") => "Cmd+Z",
            Key::Undo => "Ctrl+Z",
            Key::Redo if cfg!(target_os = "macos") => "Cmd+Shift+Z",
            Key::Redo => "Ctrl+Shift+Z",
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
            Section::Settings => Action::OpenSettings.label(),
            Section::Chat => Pane::Chat.title(),
            Section::Library => Pane::Library.title(),
            Section::SearchLibrary => Search::Library.opens().label(),
            Section::RecentlyAdded => Search::Recent.opens().label(),
            Section::SavedPlaylists => Search::Saved.opens().label(),
            Section::Users => Pane::Users.title(),
            Section::Playlist => Pane::Playlist.title(),
            Section::SearchPlaylist => Search::Playlist.opens().label(),
            Section::Help => Action::OpenHelp.label(),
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
    control(S::Settings, A::OpenSettings),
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
    control(S::Library, A::RescanLibrary),
    control(S::Library, A::StopScan),
    control(S::Library, A::SearchLibrary),
    control(S::Library, A::ShowRecentlyAdded),
    control(S::Library, A::OpenSavedPlaylists),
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
    also(S::Users, &[SPACE], A::SetReady),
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
    control(S::Playlist, A::SearchPlaylist),
    control(S::Playlist, A::GoToPlaying),
    also(S::Playlist, &[UNDO], A::UndoPlaylistChange),
    also(S::Playlist, &[REDO], A::RedoPlaylistChange),
    control(S::Playlist, A::ShareVideo),
    control(S::Playlist, A::StopSharing),
    control(S::Playlist, A::StreamFromUser),
    // searching the playlist: it goes to one video
    also(S::SearchPlaylist, &[ENTER, I::DoubleClick], A::GoToVideo),
    also(S::SearchPlaylist, &[UP], A::MoveUp),
    also(S::SearchPlaylist, &[DOWN], A::MoveDown),
    also(S::SearchPlaylist, &[ESC], A::Back),
    // the help
    control(S::Help, A::OpenHelp),
    also(S::Help, &[ESC], A::Back),
];

/// What `key` triggers in `place`.
pub fn lookup(place: Place, key: Key) -> Option<Action> {
    BINDINGS
        .iter()
        .filter(|binding| binding.section.place() == place)
        .find(|binding| binding.inputs.contains(&Input::Key(key)))
        .map(|binding| binding.action)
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

    const KEYS: [Key; 11] = [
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
    ];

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
        for place in PLACES {
            let mut bound = HashSet::new();
            let bindings = BINDINGS
                .iter()
                .filter(|binding| binding.section.place() == place);
            for input in bindings.flat_map(|binding| binding.inputs) {
                if let Input::Key(key) = input {
                    assert!(bound.insert(key), "{key:?} is bound twice in {place:?}");
                }
            }
        }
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
            let leaves = lookup(place, Key::Esc) == Some(Action::Back);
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
        for key in KEYS {
            let bound = BINDINGS
                .iter()
                .any(|binding| binding.inputs.contains(&Input::Key(key)));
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
        assert_eq!(lookup(Place::Window, Key::Space), Some(Action::SetReady));
        assert_eq!(lookup(Place::Window, Key::Del), Some(Action::Remove));
        assert_eq!(lookup(Place::Settings, Key::Space), None);
        // Enter in the settings is the action of a field, not of the place
        assert_eq!(lookup(Place::Settings, Key::Enter), None);
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::Enter),
            Some(Action::GoToVideo)
        );
        // the playlist goes to one video, and one saved playlist is added
        assert_eq!(
            lookup(Place::Search(Search::Playlist), Key::ShiftDown),
            None
        );
        assert_eq!(lookup(Place::Search(Search::Saved), Key::ShiftDown), None);
        assert_eq!(
            lookup(Place::Search(Search::Recent), Key::ShiftDown),
            Some(Action::ExtendSelection)
        );
    }
}
