//! Every key of the TUI, in one table.
//!
//! [`KEYMAP`] says which key triggers which [`Action`] where. A key press is
//! looked up in it, the footer and the help are written from it, and so is
//! the menu. No other place names a key: to bind one, add a row here.
//!
//! This follows `client/ui/DESIGN.md` §2, rules 9 and 10.

use Action as A;
use Context as C;
use Key as K;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use niketsu_core::ui::{Action, Pane};
use strum::{EnumIter, IntoEnumIterator};

/// A key, or a key held with Ctrl.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Esc,
    Tab,
    ShiftTab,
    Space,
    Backspace,
    Char(char),
    /// The letter, in lower case, held with Ctrl.
    Ctrl(char),
}

impl Key {
    /// The key of an event of the terminal, if the keymap can name it.
    pub fn of(event: &KeyEvent) -> Option<Key> {
        let held = |modifier| event.modifiers.contains(modifier);
        let key = match event.code {
            KeyCode::Up => Key::Up,
            KeyCode::Down => Key::Down,
            KeyCode::Left => Key::Left,
            KeyCode::Right => Key::Right,
            KeyCode::PageUp => Key::PageUp,
            KeyCode::PageDown => Key::PageDown,
            KeyCode::Home => Key::Home,
            KeyCode::End => Key::End,
            KeyCode::Enter => Key::Enter,
            KeyCode::Esc => Key::Esc,
            KeyCode::BackTab => Key::ShiftTab,
            KeyCode::Tab if held(KeyModifiers::SHIFT) => Key::ShiftTab,
            KeyCode::Tab => Key::Tab,
            KeyCode::Backspace => Key::Backspace,
            KeyCode::Char(char) if held(KeyModifiers::CONTROL) => {
                Key::Ctrl(char.to_ascii_lowercase())
            }
            KeyCode::Char(' ') => Key::Space,
            KeyCode::Char(char) => Key::Char(char),
            _ => return None,
        };
        Some(key)
    }

    /// The key as the footer and the help write it.
    pub fn name(self) -> String {
        let name = match self {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::Left => "Left",
            Key::Right => "Right",
            Key::PageUp => "Page Up",
            Key::PageDown => "Page Down",
            Key::Home => "Home",
            Key::End => "End",
            Key::Enter => "Enter",
            Key::Esc => "Esc",
            Key::Tab => "Tab",
            Key::ShiftTab => "Shift+Tab",
            Key::Space => "Space",
            Key::Backspace => "Backspace",
            Key::Char(char) => return char.to_string(),
            Key::Ctrl(char) => return format!("Ctrl+{}", char.to_ascii_uppercase()),
        };
        name.to_string()
    }
}

/// Where the user is: what a key means depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter)]
pub enum Context {
    /// On the main screen, with no pane entered.
    Panes,
    Users,
    Chat,
    ChatInput,
    Recently,
    Playlist,
    Menu,
    JoinRoom,
    /// The settings, on a field that takes text.
    Settings,
    SettingsJoinOnStart,
    SettingsKeepSharing,
    SettingsTheme,
    LibraryFolders,
    SearchLibrary,
    SearchPlaylist,
    SavedPlaylists,
    VideoName,
    CommandLine,
    Help,
}

impl Context {
    /// The context this one is a part of. Its bindings hold here as well.
    pub const fn within(self) -> Option<Context> {
        match self {
            Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme => Some(Context::Settings),
            _ => None,
        }
    }

    /// Whether the bindings of `other` hold here: it is this context, or
    /// the one this is a part of.
    fn has(self, other: Context) -> bool {
        self == other || self.within() == Some(other)
    }

    /// What the help calls the context: the title of the pane, or the
    /// action that opens it.
    pub const fn title(self) -> &'static str {
        match self {
            Context::Panes => Pane::TOGETHER,
            Context::Users => Pane::Users.title(),
            Context::Chat => Pane::Chat.title(),
            Context::ChatInput => Pane::Message.title(),
            Context::Recently => Pane::RecentlyAdded.title(),
            Context::Playlist => Pane::Playlist.title(),
            Context::Menu => Action::OpenMenu.label(),
            Context::JoinRoom => Action::JoinRoom.label(),
            Context::Settings
            | Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme => Action::OpenSettings.label(),
            Context::LibraryFolders => Action::OpenLibraryFolders.label(),
            Context::SearchLibrary => Action::SearchLibrary.label(),
            Context::SearchPlaylist => Action::SearchPlaylist.label(),
            Context::SavedPlaylists => Action::OpenSavedPlaylists.label(),
            Context::VideoName => Action::ShowFullName.label(),
            Context::CommandLine => Action::OpenCommandLine.label(),
            Context::Help => Action::OpenHelp.label(),
        }
    }

    /// The contexts the help has a tab for: every one that is not a part
    /// of another.
    pub fn tabs() -> impl Iterator<Item = Context> {
        Context::iter().filter(|context| context.within().is_none())
    }
}

/// Which way an action goes that steps through choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Forward,
    Back,
}

/// The keys that trigger an action in a context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub context: Context,
    /// Any of these triggers the action. With none, the action is a text
    /// field of the context: it is typed, not triggered.
    pub keys: &'static [Key],
    /// For an action that steps through choices: the keys that step back.
    pub back: &'static [Key],
    pub action: Action,
    /// Whether the footer shows the binding. The help shows all of them.
    pub in_footer: bool,
}

impl Binding {
    /// Its keys as the footer and the help write them, the ones that step
    /// back first.
    pub fn key_names(&self, separator: &str) -> String {
        let keys = self.back.iter().chain(self.keys);
        keys.map(|key| key.name())
            .collect::<Vec<_>>()
            .join(separator)
    }
}

/// A binding the help shows.
const fn bind(context: Context, keys: &'static [Key], action: Action) -> Binding {
    Binding {
        context,
        keys,
        back: &[],
        action,
        in_footer: false,
    }
}

/// A binding the footer shows as well.
const fn show(context: Context, keys: &'static [Key], action: Action) -> Binding {
    Binding {
        in_footer: true,
        ..bind(context, keys, action)
    }
}

/// A binding that steps through choices, back with `back` and on with `keys`.
const fn step(
    context: Context,
    back: &'static [Key],
    keys: &'static [Key],
    action: Action,
) -> Binding {
    Binding {
        back,
        ..show(context, keys, action)
    }
}

/// A text field of a context.
const fn field(context: Context, action: Action) -> Binding {
    bind(context, &[], action)
}

/// Every binding. Rows of a context are in the order the help lists them.
pub const KEYMAP: &[Binding] = &[
    // on the main screen, between the panes
    bind(C::Panes, &[K::Up], A::MoveUp),
    bind(C::Panes, &[K::Down], A::MoveDown),
    bind(C::Panes, &[K::Left], A::MoveLeft),
    bind(C::Panes, &[K::Right], A::MoveRight),
    show(C::Panes, &[K::Tab], A::FocusNext),
    bind(C::Panes, &[K::ShiftTab], A::FocusPrevious),
    show(C::Panes, &[K::Enter], A::Open),
    show(C::Panes, &[K::Space], A::OpenMenu),
    bind(C::Panes, &[K::Char(':')], A::OpenCommandLine),
    show(C::Panes, &[K::Char('?')], A::OpenHelp),
    show(C::Panes, &[K::Char('q')], A::Quit),
    // in the users
    bind(C::Users, &[K::Up], A::MoveUp),
    bind(C::Users, &[K::Down], A::MoveDown),
    bind(C::Users, &[K::Tab], A::FocusNext),
    bind(C::Users, &[K::ShiftTab], A::FocusPrevious),
    show(C::Users, &[K::Space], A::OpenMenu),
    bind(C::Users, &[K::Char(':')], A::OpenCommandLine),
    show(C::Users, &[K::Char('?')], A::OpenHelp),
    show(C::Users, &[K::Esc], A::Back),
    // in the chat
    bind(C::Chat, &[K::Up], A::MoveUp),
    bind(C::Chat, &[K::Down], A::MoveDown),
    bind(C::Chat, &[K::PageUp], A::PageUp),
    bind(C::Chat, &[K::PageDown], A::PageDown),
    bind(C::Chat, &[K::Home], A::MoveToFirst),
    bind(C::Chat, &[K::End], A::MoveToLast),
    bind(C::Chat, &[K::Tab], A::FocusNext),
    bind(C::Chat, &[K::ShiftTab], A::FocusPrevious),
    show(C::Chat, &[K::Space], A::OpenMenu),
    bind(C::Chat, &[K::Char(':')], A::OpenCommandLine),
    show(C::Chat, &[K::Char('?')], A::OpenHelp),
    show(C::Chat, &[K::Esc], A::Back),
    // writing a chat message: every other key is typed
    show(C::ChatInput, &[K::Enter], A::SendMessage),
    bind(C::ChatInput, &[K::Tab], A::FocusNext),
    bind(C::ChatInput, &[K::ShiftTab], A::FocusPrevious),
    show(C::ChatInput, &[K::Esc], A::Back),
    // in the recently added videos
    show(C::Recently, &[K::Enter], A::AddToPlaylist),
    show(C::Recently, &[K::Char('x')], A::ExtendSelection),
    step(C::Recently, &[K::Left], &[K::Right], A::ChooseTimespan),
    bind(C::Recently, &[K::Up], A::MoveUp),
    bind(C::Recently, &[K::Down], A::MoveDown),
    bind(C::Recently, &[K::PageUp], A::PageUp),
    bind(C::Recently, &[K::PageDown], A::PageDown),
    bind(C::Recently, &[K::Home], A::MoveToFirst),
    bind(C::Recently, &[K::End], A::MoveToLast),
    bind(C::Recently, &[K::Tab], A::FocusNext),
    bind(C::Recently, &[K::ShiftTab], A::FocusPrevious),
    bind(C::Recently, &[K::Space], A::OpenMenu),
    bind(C::Recently, &[K::Char(':')], A::OpenCommandLine),
    show(C::Recently, &[K::Char('?')], A::OpenHelp),
    show(C::Recently, &[K::Esc], A::Back),
    // in the playlist
    show(C::Playlist, &[K::Enter], A::Play),
    show(C::Playlist, &[K::Char('x')], A::ExtendSelection),
    show(C::Playlist, &[K::Char('d')], A::Remove),
    bind(C::Playlist, &[K::Char('y')], A::CopyVideos),
    show(C::Playlist, &[K::Char('p')], A::PasteVideos),
    bind(C::Playlist, &[K::Char('r')], A::ReverseSelection),
    bind(C::Playlist, &[K::Char('u')], A::UndoPlaylistChange),
    bind(C::Playlist, &[K::Char('U')], A::RedoPlaylistChange),
    show(C::Playlist, &[K::Char('/')], A::SearchPlaylist),
    bind(C::Playlist, &[K::Backspace], A::GoToPlaying),
    bind(C::Playlist, &[K::Ctrl('v')], A::AddFromClipboard),
    bind(C::Playlist, &[K::Ctrl('c')], A::CopyName),
    bind(C::Playlist, &[K::Char('f')], A::ShowFullName),
    bind(C::Playlist, &[K::Up], A::MoveUp),
    bind(C::Playlist, &[K::Down], A::MoveDown),
    bind(C::Playlist, &[K::PageUp], A::PageUp),
    bind(C::Playlist, &[K::PageDown], A::PageDown),
    bind(C::Playlist, &[K::Home], A::MoveToFirst),
    bind(C::Playlist, &[K::End], A::MoveToLast),
    bind(C::Playlist, &[K::Tab], A::FocusNext),
    bind(C::Playlist, &[K::ShiftTab], A::FocusPrevious),
    bind(C::Playlist, &[K::Space], A::OpenMenu),
    bind(C::Playlist, &[K::Char(':')], A::OpenCommandLine),
    show(C::Playlist, &[K::Char('?')], A::OpenHelp),
    show(C::Playlist, &[K::Esc], A::Back),
    // the menu: left by Esc and by the key that opened it
    bind(C::Menu, &[K::Char('l')], A::JoinRoom),
    bind(C::Menu, &[K::Char('r')], A::SetReady),
    bind(C::Menu, &[K::Char('f')], A::ShareVideo),
    bind(C::Menu, &[K::Char('u')], A::StopSharing),
    bind(C::Menu, &[K::Char('x')], A::StreamFromUser),
    bind(C::Menu, &[K::Char('/')], A::SearchLibrary),
    bind(C::Menu, &[K::Char('a')], A::ShowRecentlyAdded),
    bind(C::Menu, &[K::Char('b')], A::OpenSavedPlaylists),
    bind(C::Menu, &[K::Char('m')], A::OpenLibraryFolders),
    bind(C::Menu, &[K::Char('s')], A::RescanLibrary),
    bind(C::Menu, &[K::Char('p')], A::StopScan),
    bind(C::Menu, &[K::Char('c')], A::OpenSettings),
    bind(C::Menu, &[K::Char('h')], A::OpenHelp),
    show(C::Menu, &[K::Esc, K::Space], A::Back),
    // joining a room: every other key is typed
    bind(C::JoinRoom, &[K::Up, K::ShiftTab], A::FocusPrevious),
    bind(C::JoinRoom, &[K::Down, K::Tab], A::FocusNext),
    show(C::JoinRoom, &[K::Enter], A::JoinRoom),
    show(C::JoinRoom, &[K::Esc], A::Back),
    // the settings: every other key is typed into the relay and the port
    bind(C::Settings, &[K::Up, K::ShiftTab], A::FocusPrevious),
    bind(C::Settings, &[K::Down, K::Tab], A::FocusNext),
    field(C::Settings, A::SetRelay),
    field(C::Settings, A::SetPort),
    show(C::SettingsJoinOnStart, &[K::Space], A::SetJoinOnStart),
    show(C::SettingsKeepSharing, &[K::Space], A::SetKeepSharing),
    step(C::SettingsTheme, &[K::Left], &[K::Right], A::ChooseTheme),
    show(C::Settings, &[K::Enter], A::Confirm),
    show(C::Settings, &[K::Ctrl('d')], A::RestoreDefaults),
    show(C::Settings, &[K::Esc], A::Back),
    // the library folders: every other key is typed
    show(C::LibraryFolders, &[K::Enter], A::AddLibraryFolder),
    show(C::LibraryFolders, &[K::Ctrl('d')], A::RemoveLibraryFolder),
    bind(C::LibraryFolders, &[K::Up], A::MoveUp),
    bind(C::LibraryFolders, &[K::Down], A::MoveDown),
    show(C::LibraryFolders, &[K::Esc], A::Back),
    // searching the library: every other key is typed
    show(C::SearchLibrary, &[K::Enter], A::AddToPlaylist),
    show(C::SearchLibrary, &[K::Ctrl('x')], A::ExtendSelection),
    bind(C::SearchLibrary, &[K::Up], A::MoveUp),
    bind(C::SearchLibrary, &[K::Down], A::MoveDown),
    bind(C::SearchLibrary, &[K::PageUp], A::PageUp),
    bind(C::SearchLibrary, &[K::PageDown], A::PageDown),
    bind(C::SearchLibrary, &[K::Home], A::MoveToFirst),
    bind(C::SearchLibrary, &[K::End], A::MoveToLast),
    show(C::SearchLibrary, &[K::Esc], A::Back),
    // searching the playlist: every other key is typed
    show(C::SearchPlaylist, &[K::Enter], A::Move),
    show(C::SearchPlaylist, &[K::Ctrl('x')], A::ExtendSelection),
    show(C::SearchPlaylist, &[K::Ctrl('d')], A::Remove),
    show(C::SearchPlaylist, &[K::Ctrl('j')], A::GoToVideo),
    bind(C::SearchPlaylist, &[K::Up], A::MoveUp),
    bind(C::SearchPlaylist, &[K::Down], A::MoveDown),
    bind(C::SearchPlaylist, &[K::PageUp], A::PageUp),
    bind(C::SearchPlaylist, &[K::PageDown], A::PageDown),
    bind(C::SearchPlaylist, &[K::Home], A::MoveToFirst),
    bind(C::SearchPlaylist, &[K::End], A::MoveToLast),
    show(C::SearchPlaylist, &[K::Esc], A::Back),
    // the saved playlists: every other key is typed
    show(C::SavedPlaylists, &[K::Enter], A::AddToPlaylist),
    bind(C::SavedPlaylists, &[K::Up], A::MoveUp),
    bind(C::SavedPlaylists, &[K::Down], A::MoveDown),
    bind(C::SavedPlaylists, &[K::PageUp], A::PageUp),
    bind(C::SavedPlaylists, &[K::PageDown], A::PageDown),
    bind(C::SavedPlaylists, &[K::Home], A::MoveToFirst),
    bind(C::SavedPlaylists, &[K::End], A::MoveToLast),
    show(C::SavedPlaylists, &[K::Esc], A::Back),
    // a name shown in full: left by Esc and by the key that opened it
    show(C::VideoName, &[K::Esc, K::Char('f')], A::Back),
    // the command line: every other key is typed
    show(C::CommandLine, &[K::Enter], A::Confirm),
    show(C::CommandLine, &[K::Esc], A::Back),
    // the help: left by Esc and by the key that opened it
    show(C::Help, &[K::Left, K::ShiftTab], A::FocusPrevious),
    show(C::Help, &[K::Right, K::Tab], A::FocusNext),
    bind(C::Help, &[K::Up], A::MoveUp),
    bind(C::Help, &[K::Down], A::MoveDown),
    bind(C::Help, &[K::PageUp], A::PageUp),
    bind(C::Help, &[K::PageDown], A::PageDown),
    bind(C::Help, &[K::Home], A::MoveToFirst),
    bind(C::Help, &[K::End], A::MoveToLast),
    show(C::Help, &[K::Esc, K::Char('?')], A::Back),
];

/// What `key` triggers in `context`, and which way it steps.
pub fn lookup(context: Context, key: Key) -> Option<(Action, Step)> {
    bindings(context).find_map(|binding| {
        let step = match (binding.keys.contains(&key), binding.back.contains(&key)) {
            (true, _) => Step::Forward,
            (_, true) => Step::Back,
            _ => return None,
        };
        Some((binding.action, step))
    })
}

/// The bindings that hold in `context`: its own, then those of the context
/// it is a part of.
pub fn bindings(context: Context) -> impl Iterator<Item = &'static Binding> {
    let of = |context| {
        KEYMAP
            .iter()
            .filter(move |binding| binding.context == context)
    };
    of(context).chain(context.within().into_iter().flat_map(of))
}

/// What a line of the command line starts with while it is typed: the key
/// that opened it, as in vi. Written from the keymap, so that the prompt
/// and the key cannot part.
pub fn command_line_prompt() -> String {
    let opens = bindings(Context::Panes).find(|binding| binding.action == Action::OpenCommandLine);
    let key = opens.and_then(|binding| binding.keys.first());
    key.map(|key| key.name()).unwrap_or_default()
}

/// The bindings the help lists under `tab`: its own and those of its parts,
/// in the order of the keymap.
pub fn listed(tab: Context) -> impl Iterator<Item = &'static Binding> {
    KEYMAP
        .iter()
        .filter(move |binding| binding.context.has(tab))
}

/// The action a line of the command line starts with, and what follows it.
///
/// An action is typed as its label reads, in any case. Of two labels that
/// fit, the longer one is meant: "remove folder" is not "remove" of a video
/// called "folder".
pub fn typed(line: &str) -> Option<(Action, &str)> {
    let line = line.trim();
    let named = |action: &Action| {
        let label = action.label();
        let head = line.get(..label.len())?;
        let rest = &line[label.len()..];
        let ends = rest.is_empty() || rest.starts_with(char::is_whitespace);
        (head.eq_ignore_ascii_case(label) && ends).then_some((*action, rest.trim_start()))
    };
    Action::ALL
        .iter()
        .filter_map(named)
        .max_by_key(|(action, _)| action.label().len())
}

/// The words that follow a typed action, where each is something of its
/// own: a room, a password. Words are parted by spaces, and one that is
/// written in double quotes may hold spaces itself: `"movie night" secret`
/// is two. Nothing, if a quote is opened and not closed.
pub fn words(rest: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = rest.trim_start();
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        words.push(word.to_string());
        rest = after.trim_start();
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use niketsu_core::ui::Scope;

    use super::*;

    /// Every key a context answers to, its own and those it has from the
    /// context it is a part of.
    fn keys(context: Context) -> impl Iterator<Item = Key> {
        bindings(context).flat_map(|binding| binding.keys.iter().chain(binding.back).copied())
    }

    #[test]
    fn no_key_is_bound_twice_in_a_context() {
        for context in Context::iter() {
            let mut bound = HashSet::new();
            for key in keys(context) {
                assert!(bound.insert(key), "{key:?} is bound twice in {context:?}");
            }
        }
    }

    #[test]
    fn every_action_the_tui_offers_is_bound() {
        // the core set, which both front ends offer, and the extras of the
        // TUI: an action of either that no key triggers cannot be found
        for action in Action::ALL {
            let offered = matches!(action.scope(), Scope::CoreSet | Scope::Ratatui);
            let bound = KEYMAP.iter().any(|binding| binding.action == *action);
            assert!(bound || !offered, "{action:?} is bound in no context");
        }
    }

    #[test]
    fn every_context_can_be_left() {
        for context in Context::iter().filter(|context| *context != Context::Panes) {
            let leaves = bindings(context).any(|binding| binding.action == Action::Back);
            assert!(leaves, "{context:?} binds no key to go back");
        }
    }

    #[test]
    fn every_context_is_listed_under_a_tab_of_the_help() {
        for context in Context::iter() {
            let tabs = Context::tabs().filter(|tab| context.has(*tab)).count();
            assert_eq!(tabs, 1, "{context:?}");
        }
    }

    #[test]
    fn only_an_action_with_keys_is_in_the_footer() {
        for binding in KEYMAP {
            assert!(
                !binding.in_footer || !binding.keys.is_empty(),
                "{binding:?}"
            );
        }
    }

    #[test]
    fn every_key_has_a_name_of_its_own() {
        let mut names = HashSet::new();
        let keys: HashSet<Key> = Context::iter().flat_map(keys).collect();
        for key in keys {
            let name = key.name();
            assert!(!name.trim().is_empty(), "{key:?} has no name");
            assert!(names.insert(name), "{key:?} shares its name");
        }
    }

    #[test]
    fn a_key_of_the_terminal_is_the_key_of_the_keymap() {
        let of = |code, modifiers| Key::of(&KeyEvent::new(code, modifiers));
        let none = KeyModifiers::NONE;
        assert_eq!(of(KeyCode::Char(' '), none), Some(Key::Space));
        assert_eq!(of(KeyCode::Char('q'), none), Some(Key::Char('q')));
        // a terminal sends the shifted character, and may say Shift as well
        assert_eq!(
            of(KeyCode::Char('?'), KeyModifiers::SHIFT),
            Some(Key::Char('?'))
        );
        assert_eq!(
            of(KeyCode::Char('d'), KeyModifiers::CONTROL),
            Some(Key::Ctrl('d'))
        );
        assert_eq!(
            of(
                KeyCode::Char('D'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            ),
            Some(Key::Ctrl('d'))
        );
        assert_eq!(
            of(KeyCode::BackTab, KeyModifiers::SHIFT),
            Some(Key::ShiftTab)
        );
        assert_eq!(of(KeyCode::Tab, KeyModifiers::SHIFT), Some(Key::ShiftTab));
        assert_eq!(of(KeyCode::F(1), none), None);
    }

    #[test]
    fn a_key_steps_the_way_it_is_bound() {
        assert_eq!(
            lookup(Context::Recently, Key::Right),
            Some((Action::ChooseTimespan, Step::Forward))
        );
        assert_eq!(
            lookup(Context::Recently, Key::Left),
            Some((Action::ChooseTimespan, Step::Back))
        );
        assert_eq!(lookup(Context::Recently, Key::Char('q')), None);
    }

    #[test]
    fn a_part_of_a_context_has_its_bindings() {
        assert_eq!(
            lookup(Context::SettingsTheme, Key::Esc),
            Some((Action::Back, Step::Forward))
        );
        assert_eq!(
            lookup(Context::SettingsJoinOnStart, Key::Space),
            Some((Action::SetJoinOnStart, Step::Forward))
        );
        // typed into the relay or the port
        assert_eq!(lookup(Context::Settings, Key::Space), None);
    }

    #[test]
    fn an_action_is_typed_as_its_label_reads() {
        for action in Action::ALL {
            assert_eq!(typed(action.label()), Some((*action, "")), "{action:?}");
        }
        assert_eq!(typed("rescan library"), Some((Action::RescanLibrary, "")));
        assert_eq!(typed("  Stop Scan  "), Some((Action::StopScan, "")));
        assert_eq!(typed("rescan"), None);
        assert_eq!(typed(""), None);
    }

    #[test]
    fn a_word_in_quotes_may_hold_spaces() {
        let words = |rest| words(rest).map(|words| words.join("|"));
        assert_eq!(words("matinee"), Some("matinee".into()));
        assert_eq!(words("  matinee   secret "), Some("matinee|secret".into()));
        assert_eq!(words(r#""movie night""#), Some("movie night".into()));
        assert_eq!(
            words(r#""movie night" "open sesame""#),
            Some("movie night|open sesame".into())
        );
        assert_eq!(
            words(r#"matinee "open sesame""#),
            Some("matinee|open sesame".into())
        );
        // a room may be called nothing, and so may its password
        assert_eq!(words(r#""" """#), Some("|".into()));
        assert_eq!(words(""), Some(String::new()));
        // a quote that is not closed is no word
        assert_eq!(words(r#""movie night"#), None);
    }

    #[test]
    fn what_follows_a_typed_action_is_kept_as_typed() {
        assert_eq!(
            typed("send message hello  big world"),
            Some((Action::SendMessage, "hello  big world"))
        );
        assert_eq!(
            typed("remove Señorita Ōkami - 01.mkv"),
            Some((Action::Remove, "Señorita Ōkami - 01.mkv"))
        );
        // the longer label wins
        assert_eq!(
            typed("remove folder"),
            Some((Action::RemoveLibraryFolder, ""))
        );
        // a label is a word, not the start of one
        assert_eq!(typed("removed"), None);
        assert_eq!(typed("Señ"), None);
    }
}
