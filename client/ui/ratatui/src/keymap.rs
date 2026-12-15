//! Every key of the TUI, in one table.
//!
//! [`KEYMAP`] says which key triggers which [`Action`] where. A key press is
//! looked up in it, the footer and the help are written from it, and so is
//! the menu. No other place names a key: to bind one, add a row here.
//!
//! This follows `client/ui/DESIGN.md` §2, rules 9 and 10.

use std::sync::LazyLock;

use Action as A;
use Context as C;
use Key as K;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use niketsu_core::ui::{Action, Pane};
use strum::{EnumIter, IntoEnumIterator};

use crate::command;

/// A key, or a key held with Ctrl or Shift, or what the mouse does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    ShiftUp,
    ShiftDown,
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
    Click,
    /// A second click on a row soon after the first.
    DoubleClick,
    /// A click with Ctrl held, or with Shift where the terminal passes
    /// that on: most keep it, to mark text.
    CtrlClick,
    RightClick,
    WheelUp,
    WheelDown,
}

/// What marks text while the terminal reports the mouse: that is the
/// terminal's own, and reaches no table.
pub const MARK_TEXT: &str = "Shift+Drag";

impl Key {
    /// The key of an event of the terminal, if the keymap can name it.
    pub fn of(event: &KeyEvent) -> Option<Key> {
        let held = |modifier| event.modifiers.contains(modifier);
        let key = match event.code {
            KeyCode::Up if held(KeyModifiers::SHIFT) => Key::ShiftUp,
            KeyCode::Down if held(KeyModifiers::SHIFT) => Key::ShiftDown,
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

    /// What the mouse did, if it is anything here. A double click is told
    /// from a click by where the first one was.
    pub const fn of_mouse(event: &MouseEvent) -> Option<Key> {
        const HELD: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::SHIFT);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if event.modifiers.intersects(HELD) => {
                Some(Key::CtrlClick)
            }
            MouseEventKind::Down(MouseButton::Left) => Some(Key::Click),
            MouseEventKind::Down(MouseButton::Right) => Some(Key::RightClick),
            MouseEventKind::ScrollUp => Some(Key::WheelUp),
            MouseEventKind::ScrollDown => Some(Key::WheelDown),
            _ => None,
        }
    }

    /// Whether it is the mouse's. The help lists what that does, and the
    /// footer, which is short, does not.
    const fn is_mouse(self) -> bool {
        matches!(
            self,
            Key::Click
                | Key::DoubleClick
                | Key::CtrlClick
                | Key::RightClick
                | Key::WheelUp
                | Key::WheelDown
        )
    }

    /// What the key is where it is bound to nothing with Shift held: an
    /// arrow moves the cursor either way.
    const fn without_shift(self) -> Option<Key> {
        match self {
            Key::ShiftUp => Some(Key::Up),
            Key::ShiftDown => Some(Key::Down),
            _ => None,
        }
    }

    /// The key as the footer and the help write it.
    pub fn name(self) -> String {
        let name = match self {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::ShiftUp => "Shift+Up",
            Key::ShiftDown => "Shift+Down",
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
            Key::Click => "Click",
            Key::DoubleClick => "Double click",
            Key::CtrlClick => "Ctrl+Click",
            Key::RightClick => "Right click",
            Key::WheelUp => "Wheel up",
            Key::WheelDown => "Wheel down",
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
    Playlist,
    Menu,
    JoinRoom,
    /// The settings, on a field that takes text.
    Settings,
    SettingsJoinOnStart,
    SettingsKeepSharing,
    SettingsTheme,
    LibraryFolders,
    /// Browsing for a folder in the library folders: the list under the
    /// field has the keyboard.
    FolderBrowser,
    SearchLibrary,
    SearchPlaylist,
    Recently,
    SavedPlaylists,
    FullName,
    CommandLine,
    Help,
    /// The filter of the help, while it is typed into.
    HelpFilter,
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

    /// The tab of the help this context is listed on: its own, or that of
    /// the context it is a part of, or for the filter of the help the
    /// help's own, and for the browser of the library folders theirs. The
    /// two are no part of where they are listed: the keys there do not
    /// hold in them.
    pub const fn listed_on(self) -> Context {
        match (self, self.within()) {
            (Context::HelpFilter, _) => Context::Help,
            (Context::FolderBrowser, _) => Context::LibraryFolders,
            (_, Some(whole)) => whole,
            (context, None) => context,
        }
    }

    /// What the help calls the context: the title of the pane, or the
    /// action that opens it.
    pub const fn title(self) -> &'static str {
        match self {
            Context::Panes => Pane::TOGETHER,
            Context::Users => Pane::Users.title(),
            Context::Chat => Pane::Chat.title(),
            Context::ChatInput => Pane::Message.title(),
            Context::Playlist => Pane::Playlist.title(),
            Context::Menu => Action::OpenMenu.label(),
            Context::JoinRoom => Action::JoinRoom.label(),
            Context::Settings
            | Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme => Action::OpenSettings.label(),
            Context::LibraryFolders => Action::OpenLibraryFolders.title(),
            Context::FolderBrowser => Action::BrowseFolders.label(),
            Context::SearchLibrary => Action::SearchLibrary.label(),
            Context::SearchPlaylist => Action::SearchPlaylist.label(),
            Context::Recently => Action::ShowRecentlyAdded.title(),
            Context::SavedPlaylists => Action::OpenSavedPlaylists.title(),
            Context::FullName => Action::ShowFullName.label(),
            Context::CommandLine => Action::OpenCommandLine.label(),
            Context::Help => Action::OpenHelp.label(),
            Context::HelpFilter => Action::FilterHelp.label(),
        }
    }

    /// The contexts the help has a tab for: every one that is not a part
    /// of another.
    pub fn tabs() -> impl Iterator<Item = Context> {
        Context::iter().filter(|context| context.listed_on() == *context)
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
    /// Its keys as the help writes them, the ones that step back first.
    pub fn key_names(&self, separator: &str) -> String {
        self.names(separator, |_| true)
    }

    /// Its keys as the footer writes them: without what the mouse does.
    pub fn footer_names(&self) -> String {
        self.names("/", |key| !key.is_mouse())
    }

    fn names(&self, separator: &str, shown: fn(&Key) -> bool) -> String {
        let keys = self.back.iter().chain(self.keys).copied();
        let names = keys.filter(shown).map(Key::name);
        names.collect::<Vec<_>>().join(separator)
    }

    /// Whether the help says this binding already where it lists
    /// `before`: the same action, triggered by keys that `before` has too.
    fn said_by(&self, before: &Binding) -> bool {
        let has = |key| before.keys.contains(key) || before.back.contains(key);
        self.action == before.action && self.keys.iter().chain(self.back).all(has)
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

/// `binding`, which the help shows and the footer does not.
const fn in_help_only(binding: Binding) -> Binding {
    Binding {
        in_footer: false,
        ..binding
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
    show(C::Panes, &[K::Enter, K::Click], A::Open),
    show(C::Panes, &[K::Space], A::OpenMenu),
    bind(C::Panes, &[K::Char(':')], A::OpenCommandLine),
    show(C::Panes, &[K::Char('?')], A::OpenHelp),
    show(C::Panes, &[K::Char('q')], A::Quit),
    // in the users
    bind(C::Users, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::Users, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::Users, &[K::Tab], A::FocusNext),
    bind(C::Users, &[K::ShiftTab], A::FocusPrevious),
    show(C::Users, &[K::Space, K::RightClick], A::OpenMenu),
    bind(C::Users, &[K::Char(':')], A::OpenCommandLine),
    show(C::Users, &[K::Char('?')], A::OpenHelp),
    show(C::Users, &[K::Esc], A::Back),
    // in the chat
    bind(C::Chat, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::Chat, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::Chat, &[K::PageUp], A::PageUp),
    bind(C::Chat, &[K::PageDown], A::PageDown),
    bind(C::Chat, &[K::Home], A::MoveToFirst),
    bind(C::Chat, &[K::End], A::MoveToLast),
    bind(C::Chat, &[K::Tab], A::FocusNext),
    bind(C::Chat, &[K::ShiftTab], A::FocusPrevious),
    show(C::Chat, &[K::Space, K::RightClick], A::OpenMenu),
    bind(C::Chat, &[K::Char(':')], A::OpenCommandLine),
    show(C::Chat, &[K::Char('?')], A::OpenHelp),
    show(C::Chat, &[K::Esc], A::Back),
    // writing a chat message: every other key is typed
    show(C::ChatInput, &[K::Enter], A::SendMessage),
    bind(C::ChatInput, &[K::Tab], A::FocusNext),
    bind(C::ChatInput, &[K::ShiftTab], A::FocusPrevious),
    bind(C::ChatInput, &[K::RightClick], A::OpenMenu),
    show(C::ChatInput, &[K::Esc], A::Back),
    // in the playlist
    show(C::Playlist, &[K::Enter, K::DoubleClick], A::Play),
    show(C::Playlist, &[K::Char('x'), K::CtrlClick], A::ExtendDown),
    bind(C::Playlist, &[K::Char('X'), K::CtrlClick], A::ExtendUp),
    show(C::Playlist, &[K::Char('d')], A::Remove),
    bind(C::Playlist, &[K::Char('y')], A::CopyVideos),
    show(C::Playlist, &[K::Char('p')], A::PasteVideos),
    bind(C::Playlist, &[K::Char('r')], A::ReverseSelection),
    bind(C::Playlist, &[K::Char('u')], A::UndoPlaylistChange),
    bind(C::Playlist, &[K::Char('U')], A::RedoPlaylistChange),
    // before the search: at 80 columns the footer has no room for both
    show(C::Playlist, &[K::Char('?')], A::OpenHelp),
    show(C::Playlist, &[K::Char('/')], A::SearchPlaylist),
    bind(C::Playlist, &[K::Backspace], A::GoToPlaying),
    bind(C::Playlist, &[K::Ctrl('v')], A::AddFromClipboard),
    bind(C::Playlist, &[K::Ctrl('c')], A::CopyName),
    bind(C::Playlist, &[K::Char('f')], A::ShowFullName),
    bind(C::Playlist, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::Playlist, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::Playlist, &[K::PageUp], A::PageUp),
    bind(C::Playlist, &[K::PageDown], A::PageDown),
    bind(C::Playlist, &[K::Home], A::MoveToFirst),
    bind(C::Playlist, &[K::End], A::MoveToLast),
    bind(C::Playlist, &[K::Tab], A::FocusNext),
    bind(C::Playlist, &[K::ShiftTab], A::FocusPrevious),
    bind(C::Playlist, &[K::Space, K::RightClick], A::OpenMenu),
    bind(C::Playlist, &[K::Char(':')], A::OpenCommandLine),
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
    show(
        C::SettingsJoinOnStart,
        &[K::Space, K::Click],
        A::SetJoinOnStart,
    ),
    show(
        C::SettingsKeepSharing,
        &[K::Space, K::Click],
        A::SetKeepSharing,
    ),
    step(C::SettingsTheme, &[K::Left], &[K::Right], A::ChooseTheme),
    show(C::Settings, &[K::Enter], A::Confirm),
    show(C::Settings, &[K::Ctrl('d')], A::RestoreDefaults),
    show(C::Settings, &[K::Esc], A::Back),
    // the library folders: every other key is typed
    show(C::LibraryFolders, &[K::Enter], A::AddLibraryFolder),
    show(C::LibraryFolders, &[K::Ctrl('d')], A::RemoveLibraryFolder),
    show(C::LibraryFolders, &[K::Ctrl('b')], A::BrowseFolders),
    // as in a shell: the footer has no room for it at 80 columns
    in_help_only(step(
        C::LibraryFolders,
        &[K::ShiftTab],
        &[K::Tab],
        A::Complete,
    )),
    bind(C::LibraryFolders, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::LibraryFolders, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::LibraryFolders, &[K::Ctrl('f')], A::ShowFullName),
    show(C::LibraryFolders, &[K::Esc], A::Back),
    // browsing for a folder: the list under the field has the keyboard, and
    // every other key goes back to typing
    bind(C::FolderBrowser, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::FolderBrowser, &[K::Down, K::WheelDown], A::MoveDown),
    show(C::FolderBrowser, &[K::Left], A::MoveLeft),
    show(C::FolderBrowser, &[K::Right, K::DoubleClick], A::MoveRight),
    show(C::FolderBrowser, &[K::Enter], A::AddLibraryFolder),
    show(C::FolderBrowser, &[K::Esc], A::Back),
    bind(C::FolderBrowser, &[K::Ctrl('f')], A::ShowFullName),
    // searching the library: every other key is typed
    show(
        C::SearchLibrary,
        &[K::Enter, K::DoubleClick],
        A::AddToPlaylist,
    ),
    show(C::SearchLibrary, &[K::Ctrl('x')], A::ExtendDown),
    bind(
        C::SearchLibrary,
        &[K::ShiftDown, K::CtrlClick],
        A::ExtendDown,
    ),
    bind(C::SearchLibrary, &[K::ShiftUp, K::CtrlClick], A::ExtendUp),
    bind(C::SearchLibrary, &[K::Ctrl('f')], A::ShowFullName),
    bind(C::SearchLibrary, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::SearchLibrary, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::SearchLibrary, &[K::PageUp], A::PageUp),
    bind(C::SearchLibrary, &[K::PageDown], A::PageDown),
    bind(C::SearchLibrary, &[K::Home], A::MoveToFirst),
    bind(C::SearchLibrary, &[K::End], A::MoveToLast),
    show(C::SearchLibrary, &[K::Esc], A::Back),
    // searching the playlist: every other key is typed
    show(C::SearchPlaylist, &[K::Enter], A::Move),
    show(C::SearchPlaylist, &[K::Ctrl('x')], A::ExtendDown),
    bind(
        C::SearchPlaylist,
        &[K::ShiftDown, K::CtrlClick],
        A::ExtendDown,
    ),
    bind(C::SearchPlaylist, &[K::ShiftUp, K::CtrlClick], A::ExtendUp),
    show(C::SearchPlaylist, &[K::Ctrl('d')], A::Remove),
    // before going to a video: at 80 columns the footer cuts the last off
    show(C::SearchPlaylist, &[K::Esc], A::Back),
    show(
        C::SearchPlaylist,
        &[K::Ctrl('j'), K::DoubleClick],
        A::GoToVideo,
    ),
    bind(C::SearchPlaylist, &[K::Ctrl('f')], A::ShowFullName),
    bind(C::SearchPlaylist, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::SearchPlaylist, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::SearchPlaylist, &[K::PageUp], A::PageUp),
    bind(C::SearchPlaylist, &[K::PageDown], A::PageDown),
    bind(C::SearchPlaylist, &[K::Home], A::MoveToFirst),
    bind(C::SearchPlaylist, &[K::End], A::MoveToLast),
    // the recently added videos: Enter leaves them open, to add more
    show(C::Recently, &[K::Enter, K::DoubleClick], A::AddToPlaylist),
    show(C::Recently, &[K::Char('x'), K::CtrlClick], A::ExtendDown),
    bind(C::Recently, &[K::Char('X'), K::CtrlClick], A::ExtendUp),
    step(C::Recently, &[K::Left], &[K::Right], A::ChooseTimespan),
    bind(C::Recently, &[K::Char('f')], A::ShowFullName),
    bind(C::Recently, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::Recently, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::Recently, &[K::PageUp], A::PageUp),
    bind(C::Recently, &[K::PageDown], A::PageDown),
    bind(C::Recently, &[K::Home], A::MoveToFirst),
    bind(C::Recently, &[K::End], A::MoveToLast),
    show(C::Recently, &[K::Esc], A::Back),
    // the saved playlists: every other key is typed
    show(
        C::SavedPlaylists,
        &[K::Enter, K::DoubleClick],
        A::AddToPlaylist,
    ),
    bind(C::SavedPlaylists, &[K::Ctrl('f')], A::ShowFullName),
    bind(C::SavedPlaylists, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::SavedPlaylists, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::SavedPlaylists, &[K::PageUp], A::PageUp),
    bind(C::SavedPlaylists, &[K::PageDown], A::PageDown),
    bind(C::SavedPlaylists, &[K::Home], A::MoveToFirst),
    bind(C::SavedPlaylists, &[K::End], A::MoveToLast),
    show(C::SavedPlaylists, &[K::Esc], A::Back),
    // a name shown in full: left by Esc and by the keys that open it
    show(C::FullName, &[K::Esc, K::Char('f'), K::Ctrl('f')], A::Back),
    // the command line: every other key is typed, and so is every action
    // that is no way of moving around (`TYPED`)
    show(C::CommandLine, &[K::Enter], A::Confirm),
    step(C::CommandLine, &[K::ShiftTab], &[K::Tab], A::Complete),
    step(C::CommandLine, &[K::Up], &[K::Down], A::EarlierLines),
    show(C::CommandLine, &[K::Esc], A::Back),
    // the help: left by Esc and by the key that opened it
    show(C::Help, &[K::Left, K::ShiftTab], A::FocusPrevious),
    show(C::Help, &[K::Right, K::Tab], A::FocusNext),
    bind(C::Help, &[K::Up, K::WheelUp], A::MoveUp),
    bind(C::Help, &[K::Down, K::WheelDown], A::MoveDown),
    bind(C::Help, &[K::PageUp], A::PageUp),
    bind(C::Help, &[K::PageDown], A::PageDown),
    bind(C::Help, &[K::Home], A::MoveToFirst),
    bind(C::Help, &[K::End], A::MoveToLast),
    show(C::Help, &[K::Char('/')], A::FilterHelp),
    show(C::Help, &[K::Esc, K::Char('?')], A::Back),
    // the filter of the help: what is typed goes into it, Enter keeps it and
    // Esc drops it, and either goes back to the tabs
    field(C::HelpFilter, A::FilterHelp),
    show(C::HelpFilter, &[K::Enter], A::Confirm),
    show(C::HelpFilter, &[K::Esc], A::Back),
];

/// What `key` triggers in `context`, and which way it steps.
pub fn lookup(context: Context, key: Key) -> Option<(Action, Step)> {
    let bound = bindings(context).find_map(|binding| {
        let step = match (binding.keys.contains(&key), binding.back.contains(&key)) {
            (true, _) => Step::Forward,
            (_, true) => Step::Back,
            _ => return None,
        };
        Some((binding.action, step))
    });
    bound.or_else(|| lookup(context, key.without_shift()?))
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

/// The actions typed into the command line, each as a text field of it:
/// typed, not triggered by a key.
static TYPED: LazyLock<Vec<Binding>> = LazyLock::new(|| {
    let typed = command::commands().map(|action| field(Context::CommandLine, action));
    typed.collect()
});

/// The bindings the help lists under `tab`: its own and those of its parts,
/// in the order of the keymap, each once: a binding a row above it says
/// already is left out. The command line's are followed by every action
/// that can be typed into it.
pub fn listed(tab: Context) -> impl Iterator<Item = &'static Binding> {
    let on_tab = move |binding: &&Binding| binding.context.listed_on() == tab;
    let said_above = move |at: usize, binding: &Binding| {
        let mut above = KEYMAP[..at].iter().filter(on_tab);
        above.any(|before| binding.said_by(before))
    };
    let typed = TYPED.iter().filter(move |_| tab == Context::CommandLine);
    KEYMAP
        .iter()
        .enumerate()
        .filter(move |(at, binding)| on_tab(binding) && !said_above(*at, binding))
        .map(|(_, binding)| binding)
        .chain(typed)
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
            // the click that extends the selection reaches either way, and is
            // answered without a look into the table
            for key in keys(context).filter(|key| *key != Key::CtrlClick) {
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
            let tabs = Context::tabs()
                .filter(|tab| context.listed_on() == *tab)
                .count();
            assert_eq!(tabs, 1, "{context:?}");
        }
    }

    #[test]
    fn a_name_is_shown_in_full_from_every_list_that_cuts_it_and_left_by_its_key() {
        let lists = [
            Context::Playlist,
            Context::SearchLibrary,
            Context::SearchPlaylist,
            Context::Recently,
            Context::SavedPlaylists,
            Context::LibraryFolders,
            Context::FolderBrowser,
        ];
        for list in lists {
            let shows = bindings(list).find(|binding| binding.action == Action::ShowFullName);
            let shows = shows.unwrap_or_else(|| panic!("{list:?} shows no name in full"));
            for key in shows.keys {
                let back = lookup(Context::FullName, *key);
                assert_eq!(back, Some((Action::Back, Step::Forward)), "{list:?}");
            }
        }
    }

    #[test]
    fn the_help_lists_a_key_once_per_tab() {
        for tab in Context::tabs() {
            let rows: Vec<&Binding> = listed(tab).collect();
            for (at, binding) in rows.iter().enumerate() {
                let again = rows[..at].iter().any(|before| binding.said_by(before));
                assert!(!again, "{binding:?} is listed twice on {tab:?}");
            }
        }
        // browsing adds to the library folders' tab only what is its own
        let library_folders: Vec<Action> = listed(Context::LibraryFolders)
            .map(|binding| binding.action)
            .collect();
        let once = |action| library_folders.iter().filter(|a| **a == action).count();
        assert_eq!(once(Action::MoveUp), 1);
        assert_eq!(once(Action::AddLibraryFolder), 1);
        assert_eq!(once(Action::MoveLeft), 1);
        assert_eq!(once(Action::MoveRight), 1);
        // the same key to other words is listed
        let help: Vec<Action> = listed(Context::Help).map(|b| b.action).collect();
        assert!(help.contains(&Action::Confirm));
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
        assert_eq!(of(KeyCode::Up, KeyModifiers::SHIFT), Some(Key::ShiftUp));
        assert_eq!(of(KeyCode::Down, KeyModifiers::SHIFT), Some(Key::ShiftDown));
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
    fn an_arrow_held_with_shift_is_the_arrow_where_it_is_bound_to_nothing_else() {
        let does = |context| lookup(context, Key::ShiftUp).map(|(action, _)| action);
        assert_eq!(does(Context::SearchLibrary), Some(Action::ExtendUp));
        assert_eq!(does(Context::Playlist), Some(Action::MoveUp));
        assert_eq!(does(Context::ChatInput), None);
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
}
