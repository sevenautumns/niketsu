//! The window without a window: its view is laid out by iced's headless
//! [`simulator`], a click or a key goes to the widget it hits, and the
//! messages that come out are handled as the runtime would handle them.
//!
//! What core is asked for is read at the core end of the model, as in the
//! tests of the TUI. No test writes a file of the user: the config is
//! core's to save, and the window's own goes to a saver of the test.
//!
//! The simulator finds a button or a label by its text, and a field by its
//! id. It does not find the text of a chat line or of a found video (rich
//! text), the label of a switch or the entries of a list to pick from, and
//! its widgets do not outlive a message, so a drag cannot be simulated:
//! those are tested by their messages. A picture of the window is not
//! compared; how it looks needs a person.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::SystemTime;

use futures::{FutureExt, StreamExt};
use iced::keyboard::key::Named;
use iced::widget::{Id, pane_grid};
use iced::{Task, Theme};
use iced_test::runtime::{self, clipboard, task};
use iced_test::selector::Candidate;
use iced_test::simulator;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::UserList;
use niketsu_core::ui::{
    Action, FileDatabaseChange, FileRequest, FileShareChange, PlaylistChange, RestoreDefaults,
    RoomChange, RoomStatus, Scope, SettingsChange, TextField, UserChange, UserInterface,
    UserInterfaceEvent, UserInterfaceTrait, UserMessage, UserRow, VideoChange,
};
use niketsu_core::user::UserStatus;

use crate::config::IcedConfig;
use crate::message::{KeyPress, Message, MessageHandler, ModelChanged, PaneResized};
use crate::perform::{Place, Unsupported};
use crate::view::{Flags, ViewModel};
use crate::widget::chat::message::MessageInput;
use crate::widget::chat::{self};
use crate::widget::file_search::message::{Click, Query};
use crate::widget::playlist::message::{AddVideo, Dragged, Interaction, OpenContext};
use crate::widget::playlist::{FileInteraction, VideoIndex};
use crate::widget::settings::message::{PortInput, RemoveFolder, ThemeChange};
use crate::widget::settings::{FOLDER, PORT, RELAY, ROOM, USERNAME};

const ME: &str = "alice";
const LOUNGE: &str = "lounge";

const FIRST: &str = "Harbour Lights - 01.mkv";
const PLAYING: &str = "Harbour Lights - 02.mkv";
const THIRD: &str = "Harbour Lights - 03.mkv";
const NOT_IN_LIBRARY: &str = "Lost Reel.mkv";
const NOT_IN_PLAYLIST: &str = "Winter Garden.mkv";

thread_local! {
    /// What the window of this test wrote down as its own, in order. A
    /// test runs on a thread of its own.
    static SAVED: RefCell<Vec<IcedConfig>> = const { RefCell::new(Vec::new()) };
}

/// Keeps the window's own config where the test can read it, in place of
/// the user's file.
fn save(config: &IcedConfig) -> anyhow::Result<()> {
    SAVED.with_borrow_mut(|saved| saved.push(config.clone()));
    Ok(())
}

fn saved() -> Vec<IcedConfig> {
    SAVED.with_borrow(Vec::clone)
}

/// The config of the tests' user, who does not join on start.
fn config() -> Config {
    Config {
        username: ME.into(),
        room: LOUNGE.into(),
        password: "secret".into(),
        media_dirs: vec!["/videos/shows".into(), "/videos/films".into()],
        ..Default::default()
    }
}

fn user(name: &str, ready: bool) -> UserStatus {
    UserChange {
        name: name.into(),
        ready,
    }
    .into()
}

/// A user who hosts the room.
fn host(name: &str, ready: bool) -> UserStatus {
    UserStatus {
        hosts: true,
        ..user(name, ready)
    }
}

fn library() -> FileStore {
    let video = |name: &str| {
        let path = PathBuf::from("/videos/shows").join(name);
        FileEntry::new(name.to_string(), path, Some(SystemTime::UNIX_EPOCH))
    };
    FileStore::from_iter([FIRST, PLAYING, THIRD, NOT_IN_PLAYLIST].map(video))
}

fn playlist() -> Playlist {
    Playlist::from_iter([FIRST, PLAYING, THIRD, NOT_IN_LIBRARY])
}

/// The window and the core end of its model.
struct Window {
    view_model: ViewModel,
    core: UserInterface,
    /// What the clipboard holds when the window reads it.
    clipboard: Option<String>,
}

impl Window {
    /// The window as it starts with `config`.
    fn started(config: Config) -> Self {
        SAVED.with_borrow_mut(Vec::clear);
        let core = UserInterface::new(&config);
        let view_model = ViewModel::new(Flags {
            iced_config: IcedConfig::default(),
            save_iced_config: save,
            ui_model: core.model().clone(),
        });
        Self {
            view_model,
            core,
            clipboard: None,
        }
    }

    /// The window of a user in a room with two others, of whom bob hosts
    /// it, a library and a playlist with a playing video, who has left the
    /// settings it starts with.
    async fn in_room() -> Self {
        let mut window = Self::started(config());
        assert_eq!(window.place(), Place::Settings);
        window.send(Action::Back).await;

        let core = &mut window.core;
        core.user_list(UserList::new(
            LOUNGE.into(),
            [user(ME, false), host("bob", true), user("carol", false)],
        ));
        core.room_status(RoomStatus::InRoom {
            name: LOUNGE.into(),
            hosting: false,
        });
        core.file_database(library());
        core.file_database_status(1.0);
        core.playlist(playlist());
        core.video_change(Some(Video::from(PLAYING)));
        window.published();
        window
    }

    /// Takes in what core published, as the window does on its notify.
    fn published(&mut self) {
        let _snap_the_chat = ModelChanged.handle(&mut self.view_model);
    }

    /// Handles `message` as the runtime does: what its task gives is
    /// handled as well, and the clipboard is the one of the test.
    async fn send(&mut self, message: impl Into<Message>) {
        let mut messages = VecDeque::from([message.into()]);
        while let Some(message) = messages.pop_front() {
            let task: Task<Message> = message.handle(&mut self.view_model);
            let mut asked =
                task::into_stream(task).unwrap_or_else(|| futures::stream::empty().boxed());
            while let Some(action) = asked.next().await {
                match action {
                    runtime::Action::Output(message) => messages.push_back(message),
                    runtime::Action::Clipboard(clipboard::Action::Read { channel, .. }) => {
                        let _ = channel.send(self.clipboard.clone());
                    }
                    // a focus, a scroll: nothing a test without a window has
                    _ => {}
                }
            }
            self.published();
        }
    }

    /// The messages of a click on what shows `text`.
    fn clicked(&self, text: &str) -> Vec<Message> {
        let mut ui = simulator(self.view_model.view());
        if let Err(error) = ui.click(text) {
            panic!("{text:?} cannot be clicked: {error}");
        }
        ui.into_messages().collect()
    }

    /// Clicks what shows `text`: a button by its label.
    async fn click(&mut self, text: &str) {
        for message in self.clicked(text) {
            self.send(message).await;
        }
    }

    /// Types `text` into the field `id`, behind what it holds. The view is
    /// laid out anew for each character, as it is in the window.
    async fn type_into(&mut self, id: &'static str, text: &str) {
        let mut character = [0; 4];
        for typed in text.chars() {
            let mut ui = simulator(self.view_model.view());
            ui.click(Id::new(id)).expect("a field with this id");
            ui.typewrite(typed.encode_utf8(&mut character));
            let messages: Vec<Message> = ui.into_messages().collect();
            for message in messages {
                self.send(message).await;
            }
        }
    }

    /// Presses `key` in the field `id`.
    async fn press_in(&mut self, id: &'static str, key: Named) {
        let mut ui = simulator(self.view_model.view());
        ui.click(Id::new(id)).expect("a field with this id");
        ui.tap_key(key);
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            self.send(message).await;
        }
    }

    /// A key pressed while no field has the focus.
    async fn press(&mut self, key: Named) {
        let captured = false;
        self.send(KeyPress { key, captured }).await;
    }

    /// Every plain text the window shows: labels, buttons, headings, rows.
    fn texts(&self) -> Vec<String> {
        let mut texts = Vec::new();
        let mut ui = simulator(self.view_model.view());
        let _nothing_is_looked_for = ui.find(|candidate: Candidate<'_>| {
            if let Candidate::Text { content, .. } = candidate {
                texts.push(content.to_string());
            }
            None::<()>
        });
        texts
    }

    fn shows(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown == text)
    }

    fn place(&self) -> Place {
        self.view_model.place()
    }

    /// What the window has asked of core since this was last called.
    fn asked(&mut self) -> Vec<UserInterfaceEvent> {
        std::iter::from_fn(|| self.core.event().now_or_never()).collect()
    }

    /// The playlist core was last asked for.
    fn asked_playlist(&mut self) -> Vec<String> {
        let asked = self.asked();
        let Some(UserInterfaceEvent::PlaylistChange(PlaylistChange { playlist })) = asked.last()
        else {
            panic!("the last thing asked for is no playlist: {asked:?}");
        };
        playlist
            .iter()
            .map(|video| video.as_str().to_string())
            .collect()
    }

    /// Picks the video `name` of the playlist, as a press on its row does.
    async fn pick(&mut self, name: &str) {
        let video = self.video(name);
        self.send(Interaction {
            video: Some(video),
            interaction: FileInteraction::None,
        })
        .await;
    }

    /// The video `name` and where it is in the playlist.
    fn video(&self, name: &str) -> VideoIndex {
        let video = Video::from(name);
        let playlist = self.view_model.model.playlist.get_inner_arc();
        let index = playlist.find(&video).expect("a video of the playlist");
        VideoIndex { index, video }
    }
}

fn settings_of(config: &Config) -> SettingsChange {
    SettingsChange {
        relay: config.relay.clone(),
        port: config.port,
        auto_connect: config.auto_connect,
        auto_share: config.auto_share,
    }
}

// the settings

#[tokio::test]
async fn a_room_is_asked_for_on_start_unless_it_is_joined_without_asking() {
    let window = Window::started(config());
    assert_eq!(window.place(), Place::Settings);
    assert!(window.shows(Action::JoinRoom.label()));

    let joining = Config {
        auto_connect: true,
        ..config()
    };
    let window = Window::started(joining);
    assert_eq!(window.place(), Place::Window);
    assert!(!window.shows(Action::JoinRoom.label()));
}

#[tokio::test]
async fn joining_asks_for_the_room_and_the_name_and_leaves_the_settings() {
    let mut window = Window::started(config());
    window.type_into(ROOM, "2").await;
    window.type_into(USERNAME, "x").await;
    assert_eq!(window.asked(), [], "typing asks for nothing");

    window.click(Action::JoinRoom.label()).await;
    let room = RoomChange {
        room: format!("{LOUNGE}2").into(),
        password: "secret".into(),
    };
    let name = UserChange {
        name: format!("{ME}x").into(),
        ready: false,
    };
    assert_eq!(window.asked(), [room.into(), name.into()]);
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn enter_in_a_field_of_the_join_form_joins() {
    let mut window = Window::started(config());
    window.press_in(ROOM, Named::Enter).await;
    let asked = window.asked();
    assert!(
        matches!(asked.first(), Some(UserInterfaceEvent::RoomChange(_))),
        "{asked:?}"
    );
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn what_was_typed_and_not_joined_with_is_gone() {
    let mut window = Window::started(config());
    window.type_into(ROOM, "x").await;
    window.press(Named::Escape).await;
    assert_eq!(window.place(), Place::Window);
    assert_eq!(window.asked(), []);

    window.click(Action::OpenSettings.label()).await;
    window.click(Action::JoinRoom.label()).await;
    let room = RoomChange {
        room: LOUNGE.into(),
        password: "secret".into(),
    };
    assert_eq!(window.asked().first(), Some(&room.into()));
}

#[tokio::test]
async fn the_join_form_follows_core_and_keeps_what_is_typed() {
    let mut window = Window::started(config());
    window.type_into(USERNAME, "x").await;

    // core has another room, and another name
    let changed = Config {
        username: "bob".into(),
        room: "matinee".into(),
        ..config()
    };
    window.core.config(changed);
    window.published();

    window.click(Action::JoinRoom.label()).await;
    let room = RoomChange {
        room: "matinee".into(),
        password: "secret".into(),
    };
    let name = UserChange {
        name: format!("{ME}x").into(),
        ready: false,
    };
    assert_eq!(window.asked(), [room.into(), name.into()]);
}

#[tokio::test]
async fn the_settings_say_only_what_core_has_words_for() {
    let window = Window::started(config());
    let config = config();
    let mut expected: Vec<&str> = vec![
        Action::OpenSettings.label(),
        Action::RestoreDefaults.label(),
        Action::Back.label(),
        TextField::Username.label(),
        TextField::Room.label(),
        TextField::Password.label(),
        Action::JoinRoom.label(),
        TextField::Relay.label(),
        TextField::Port.label(),
        Action::SetJoinOnStart.label(),
        Action::SetKeepSharing.label(),
        Action::ChooseTheme.label(),
        Action::OpenLibraryFolders.label(),
    ];
    for folder in &config.media_dirs {
        expected.extend([folder.as_str(), Action::RemoveLibraryFolder.label()]);
    }
    expected.push(Action::AddLibraryFolder.label());

    // the modal lies on the window: its texts are the last ones
    let texts = window.texts();
    let modal = &texts[texts.len() - expected.len()..];
    assert_eq!(modal, expected);
}

#[tokio::test]
async fn a_switch_is_asked_for_when_it_is_turned() {
    let mut window = Window::started(config());
    window.send(Action::SetJoinOnStart).await;
    let joining = SettingsChange {
        auto_connect: true,
        ..settings_of(&config())
    };
    assert_eq!(window.asked(), [joining.clone().into()]);

    // the other one, ahead of core's answer
    window.send(Action::SetKeepSharing).await;
    let sharing = SettingsChange {
        auto_share: true,
        ..joining
    };
    assert_eq!(window.asked(), [sharing.clone().into()]);

    // and back
    window.send(Action::SetJoinOnStart).await;
    let asking = SettingsChange {
        auto_connect: false,
        ..sharing
    };
    assert_eq!(window.asked(), [asking.clone().into()]);
    window.send(Action::SetKeepSharing).await;
    let neither = SettingsChange {
        auto_share: false,
        ..asking
    };
    assert_eq!(window.asked(), [neither.into()]);
    assert_eq!(window.place(), Place::Settings, "a switch leaves no form");
}

#[tokio::test]
async fn the_relay_and_the_port_are_asked_for_by_enter() {
    let mut window = Window::started(config());
    let kept = settings_of(&config());

    // Enter where nothing was typed asks for nothing
    window.press_in(RELAY, Named::Enter).await;
    window.press_in(PORT, Named::Enter).await;
    assert_eq!(window.asked(), []);

    window.type_into(RELAY, ".example").await;
    assert_eq!(window.asked(), [], "typing asks for nothing");
    window.press_in(RELAY, Named::Enter).await;
    let relay = SettingsChange {
        relay: format!("{}.example", kept.relay),
        ..kept.clone()
    };
    assert_eq!(window.asked(), [relay.clone().into()]);
    assert_eq!(window.place(), Place::Settings, "Enter leaves no form");

    // the port, ahead of core's answer: the relay is the one asked for
    window.send(PortInput("700".into())).await;
    window.press_in(PORT, Named::Enter).await;
    let port = SettingsChange { port: 700, ..relay };
    assert_eq!(window.asked(), [port.clone().into()]);

    // Enter in either field takes over both
    window.type_into(RELAY, ".org").await;
    window.type_into(PORT, "1").await;
    window.press_in(RELAY, Named::Enter).await;
    let both = SettingsChange {
        relay: format!("{}.org", port.relay),
        port: 7001,
        ..port
    };
    assert_eq!(window.asked(), [both.into()]);
}

#[tokio::test]
async fn a_port_that_is_not_a_port_is_not_asked_for() {
    let mut window = Window::started(config());
    for not_a_port in ["", "77x", "65536", "-1"] {
        window.send(PortInput(not_a_port.into())).await;
        window.type_into(RELAY, "x").await;
        window.press_in(PORT, Named::Enter).await;
        window.press_in(RELAY, Named::Enter).await;
        assert_eq!(window.asked(), [], "{not_a_port:?}");
    }

    // a switch is asked for with the relay and the port core has
    window.send(Action::SetKeepSharing).await;
    let sharing = SettingsChange {
        auto_share: true,
        ..settings_of(&config())
    };
    assert_eq!(window.asked(), [sharing.into()]);
}

#[tokio::test]
async fn the_relay_and_the_port_follow_core_and_keep_what_is_typed() {
    let mut window = Window::started(config());
    window.type_into(RELAY, "x").await;

    // core has another relay, and another port
    let changed = Config {
        relay: "relay.example".into(),
        port: 7000,
        ..config()
    };
    window.core.config(changed.clone());
    window.published();

    window.press_in(PORT, Named::Enter).await;
    let typed = SettingsChange {
        relay: format!("{}x", config().relay),
        ..settings_of(&changed)
    };
    assert_eq!(window.asked(), [typed.into()]);
}

#[tokio::test]
async fn a_relay_that_was_typed_and_not_entered_is_gone() {
    let mut window = Window::started(config());
    window.type_into(RELAY, "x").await;
    window.click(Action::Back.label()).await;
    window.click(Action::OpenSettings.label()).await;
    window.press_in(RELAY, Named::Enter).await;
    assert_eq!(window.asked(), [], "Back drops what was typed");

    // and so does Restore defaults, whose answer the fields then follow
    window.type_into(RELAY, "x").await;
    window.click(Action::RestoreDefaults.label()).await;
    assert_eq!(window.asked(), [RestoreDefaults.into()]);
    let restored = Config {
        port: 700,
        ..config()
    };
    window.core.config(restored.clone());
    window.published();
    window.type_into(PORT, "1").await;
    window.press_in(PORT, Named::Enter).await;
    let port = SettingsChange {
        port: 7001,
        ..settings_of(&restored)
    };
    assert_eq!(window.asked(), [port.into()]);
}

#[tokio::test]
async fn a_library_folder_is_asked_for_as_it_is_added_or_removed() {
    let mut window = Window::started(config());
    let folders = |folders: &[&str]| {
        let paths = folders.iter().map(PathBuf::from).collect();
        UserInterfaceEvent::from(FileDatabaseChange::ChangePaths(paths))
    };

    // nothing typed, nothing added
    window.click(Action::AddLibraryFolder.label()).await;
    assert_eq!(window.asked(), []);

    window.type_into(FOLDER, "/new").await;
    window.click(Action::AddLibraryFolder.label()).await;
    let added = ["/videos/shows", "/videos/films", "/new"];
    assert_eq!(window.asked(), [folders(&added)]);
    assert!(window.shows("/new"), "shown ahead of core's answer");

    // Enter in the field adds as well, and the field is empty again
    window.type_into(FOLDER, "/b").await;
    window.press_in(FOLDER, Named::Enter).await;
    let added = ["/videos/shows", "/videos/films", "/new", "/b"];
    assert_eq!(window.asked(), [folders(&added)]);

    // the button of the first folder
    window.click(Action::RemoveLibraryFolder.label()).await;
    assert_eq!(window.asked(), [folders(&added[1..])]);
    assert!(!window.shows("/videos/shows"));

    window.send(RemoveFolder(7)).await;
    assert_eq!(window.asked(), [], "no folder is there");
}

#[tokio::test]
async fn a_theme_is_written_down_when_it_is_picked() {
    let mut window = Window::started(config());
    window.send(ThemeChange(Theme::Light)).await;
    let themes: Vec<Theme> = saved().into_iter().map(|own| own.theme).collect();
    assert_eq!(themes, [Theme::Light]);
    assert_eq!(window.view_model.iced_config.theme, Theme::Light);
    assert_eq!(window.asked(), [], "a theme is the window's own");
}

#[tokio::test]
async fn restore_defaults_asks_core_and_takes_the_first_theme() {
    let mut window = Window::started(config());
    window.send(ThemeChange(Theme::Light)).await;
    window.click(Action::RestoreDefaults.label()).await;
    assert_eq!(window.asked(), [RestoreDefaults.into()]);

    let first = IcedConfig::default().theme;
    assert_eq!(window.view_model.iced_config.theme, first);
    assert_eq!(saved().last().map(|own| own.theme.clone()), Some(first));
}

#[tokio::test(start_paused = true)]
async fn the_split_of_the_panes_is_written_down_once_it_rests() {
    let mut window = Window::in_room().await;
    let split = *window
        .view_model
        .panes
        .layout()
        .splits()
        .next()
        .expect("the split between the two panes");
    let dragged = |ratio: f32| PaneResized(pane_grid::ResizeEvent { split, ratio });

    // two events of one drag: each waits for the split to rest
    let first = dragged(0.3).handle(&mut window.view_model);
    let second = dragged(0.4).handle(&mut window.view_model);
    assert_eq!(saved().len(), 0);
    for rested in [first, second] {
        let mut rested = task::into_stream(rested).expect("a wait");
        while let Some(action) = rested.next().await {
            if let runtime::Action::Output(message) = action {
                window.send(message).await;
            }
        }
    }
    let ratios: Vec<f32> = saved().into_iter().map(|own| own.pane_ratio).collect();
    assert_eq!(ratios, [0.4]);
}

// the main window

#[tokio::test]
async fn the_controls_of_the_window_ask_core() {
    let mut window = Window::in_room().await;
    window.click(Action::ShareVideo.label()).await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);

    window.core.video_share(true);
    window.published();
    assert!(!window.shows(Action::ShareVideo.label()));
    window.click(Action::StopSharing.label()).await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);

    window.click(Action::RescanLibrary.label()).await;
    assert_eq!(window.asked(), [FileDatabaseChange::StartUpdate.into()]);
    window.core.file_database_status(0.4);
    window.published();
    window.click(Action::StopScan.label()).await;
    assert_eq!(window.asked(), [FileDatabaseChange::StopUpdate.into()]);
}

#[tokio::test]
async fn the_host_is_marked_on_their_row_and_the_mark_moves_with_the_room() {
    // what the users pane writes behind a name: " (you, host)"
    let marks = |window: &Window, name: &str| -> Vec<String> {
        let texts = window.texts();
        let row = texts.iter().position(|text| text == name);
        let behind = row.and_then(|row| texts.get(row + 1));
        let marks = behind.and_then(|text| text.strip_prefix(" (")?.strip_suffix(')'));
        let marks = marks.map(|marks| marks.split(", ").map(String::from).collect());
        marks.unwrap_or_default()
    };

    // bob hosts, and this user sees it on bob's row
    let mut window = Window::in_room().await;
    assert_eq!(marks(&window, ME), [UserRow::YOU]);
    assert_eq!(marks(&window, "bob"), [UserRow::HOST]);
    assert!(marks(&window, "carol").is_empty());

    // the room gets another host
    let users = [user(ME, false), user("bob", true), host("carol", false)];
    window.core.user_list(UserList::new(LOUNGE.into(), users));
    window.published();
    assert_eq!(marks(&window, ME), [UserRow::YOU]);
    assert!(marks(&window, "bob").is_empty());
    assert_eq!(marks(&window, "carol"), [UserRow::HOST]);

    // and then this user
    let users = [host(ME, false), user("bob", true), user("carol", false)];
    window.core.user_list(UserList::new(LOUNGE.into(), users));
    window.published();
    assert_eq!(marks(&window, ME), [UserRow::YOU, UserRow::HOST]);
    assert!(marks(&window, "bob").is_empty());
}

#[tokio::test]
async fn streaming_is_offered_when_someone_shares_what_the_user_has_not() {
    let mut window = Window::in_room().await;
    let stream = Action::StreamFromUser.label();
    assert_eq!(window.clicked(stream).len(), 0, "nothing to stream");

    // the playing video is one the user has no file for, and carol shares
    let mut carol = user("carol", false);
    carol.offers = Some(niketsu_core::chunk::SharedFile {
        name: NOT_IN_LIBRARY.into(),
        size: 1,
    });
    let users = [user(ME, false), host("bob", true), carol];
    window.core.user_list(UserList::new(LOUNGE.into(), users));
    window.core.video_change(Some(Video::from(NOT_IN_LIBRARY)));
    window.published();
    window.click(stream).await;
    assert_eq!(window.asked(), [FileRequest {}.into()]);
}

#[tokio::test]
async fn a_message_is_sent_by_enter_and_by_its_button() {
    let mut window = Window::in_room().await;
    window.click(Action::SendMessage.label()).await;
    assert_eq!(window.asked(), [], "nothing typed, nothing sent");

    window.type_into(chat::MESSAGE, "hi").await;
    window.press_in(chat::MESSAGE, Named::Enter).await;
    let sent = |message: &str| {
        UserInterfaceEvent::from(UserMessage {
            message: message.into(),
        })
    };
    assert_eq!(window.asked(), [sent("hi")]);

    // the field is empty again
    window.send(MessageInput("back soon".into())).await;
    window.click(Action::SendMessage.label()).await;
    assert_eq!(window.asked(), [sent("back soon")]);
}

#[tokio::test]
async fn space_sets_ready_in_the_window_and_escape_leaves_a_modal() {
    let mut window = Window::in_room().await;
    window.press(Named::Space).await;
    let ready = UserChange {
        name: ME.into(),
        ready: true,
    };
    assert_eq!(window.asked(), [ready.into()]);

    // a space typed into a field is text
    let (key, captured) = (Named::Space, true);
    window.send(KeyPress { key, captured }).await;
    assert_eq!(window.asked(), []);

    for open in [Action::OpenSettings, Action::SearchLibrary] {
        window.click(open.label()).await;
        assert_ne!(window.place(), Place::Window);
        window.press(Named::Space).await;
        assert_eq!(window.asked(), [], "not below a modal");
        window.press(Named::Escape).await;
        assert_eq!(window.place(), Place::Window);
    }
}

// the playlist

#[tokio::test]
async fn the_menu_of_a_video_plays_and_removes_it() {
    let mut window = Window::in_room().await;
    let video = window.video(THIRD);
    window.send(OpenContext { video }).await;
    assert_eq!(window.place(), Place::VideoMenu);
    window.click(Action::Play.label()).await;
    let played = VideoChange {
        video: Video::from(THIRD),
    };
    assert_eq!(window.asked(), [played.into()]);
    assert_eq!(window.place(), Place::Window);

    let video = window.video(FIRST);
    window.send(OpenContext { video }).await;
    window.click(Action::Remove.label()).await;
    assert_eq!(window.asked_playlist(), [PLAYING, THIRD, NOT_IN_LIBRARY]);
    assert_eq!(window.place(), Place::Window);
    assert!(!window.shows(FIRST));
}

#[tokio::test]
async fn the_picked_video_is_the_one_played_and_removed() {
    let mut window = Window::in_room().await;
    // nothing picked, nothing done
    window.send(Action::Play).await;
    window.send(Action::Remove).await;
    assert_eq!(window.asked(), []);

    window.pick(THIRD).await;
    window.send(Action::Play).await;
    let played = VideoChange {
        video: Video::from(THIRD),
    };
    assert_eq!(window.asked(), [played.into()]);

    // not while a modal lies on the playlist
    window.click(Action::OpenSettings.label()).await;
    window.send(Action::Remove).await;
    assert_eq!(window.asked(), []);
    window.press(Named::Escape).await;

    window.send(Action::Remove).await;
    assert_eq!(window.asked_playlist(), [FIRST, PLAYING, NOT_IN_LIBRARY]);
    // the video that is gone is picked no more
    window.send(Action::Remove).await;
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn a_dragged_video_goes_where_it_is_dropped() {
    let mut window = Window::in_room().await;
    let dragged = |name: &str, to: usize| Dragged {
        video: Video::from(name),
        to,
    };
    // in front of the first
    window.send(dragged(THIRD, 0)).await;
    assert_eq!(
        window.asked_playlist(),
        [THIRD, FIRST, PLAYING, NOT_IN_LIBRARY]
    );
    // behind the last
    window.send(dragged(THIRD, 4)).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, NOT_IN_LIBRARY, THIRD]
    );
    // down by one: in front of the video two places on
    window.send(dragged(FIRST, 2)).await;
    assert_eq!(
        window.asked_playlist(),
        [PLAYING, FIRST, NOT_IN_LIBRARY, THIRD]
    );
    // dropped where it is, and a video that is gone: nothing
    window.send(dragged(PLAYING, 0)).await;
    window.send(dragged(PLAYING, 1)).await;
    window.send(dragged("Gone.mkv", 0)).await;
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn a_picked_video_stays_picked_where_the_playlist_moves_it() {
    let mut window = Window::in_room().await;
    window.pick(THIRD).await;
    assert_eq!(window.view_model.playlist_widget_state.picked(), Some(2));

    window.core.playlist(Playlist::from_iter([THIRD, FIRST]));
    window.published();
    assert_eq!(window.view_model.playlist_widget_state.picked(), Some(0));

    window.core.playlist(Playlist::from_iter([FIRST]));
    window.published();
    assert_eq!(window.view_model.playlist_widget_state.picked(), None);
}

#[tokio::test]
async fn a_video_from_outside_lands_below_the_picked_one_or_at_the_end() {
    let mut window = Window::in_room().await;
    // a file dropped on the window, by its name
    let dropped = AddVideo::file(&PathBuf::from("/downloads/Dropped.mkv")).expect("a name");
    window.send(dropped).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY, "Dropped.mkv"]
    );

    // what the clipboard holds
    window.pick(FIRST).await;
    window.clipboard = Some("https://example.org/watch".into());
    window.send(Action::AddFromClipboard).await;
    assert_eq!(
        window.asked_playlist(),
        [
            FIRST,
            "https://example.org/watch",
            PLAYING,
            THIRD,
            NOT_IN_LIBRARY,
            "Dropped.mkv"
        ]
    );

    // an empty clipboard, and a paste below a modal
    window.clipboard = None;
    window.send(Action::AddFromClipboard).await;
    window.clipboard = Some("Other.mkv".into());
    window.click(Action::OpenSettings.label()).await;
    window.send(Action::AddFromClipboard).await;
    assert_eq!(window.asked(), []);
}

// the search of the library

#[tokio::test]
async fn a_found_video_lands_below_the_picked_one_or_at_the_end() {
    let mut window = Window::in_room().await;
    window.click(Action::SearchLibrary.label()).await;
    assert_eq!(window.place(), Place::Search);
    let search = &window.view_model.file_search_widget_state;
    assert!(search.under_cursor().is_some(), "all videos are found");

    window
        .send(Query {
            query: "winter".into(),
        })
        .await;
    let found = window.view_model.file_search_widget_state.under_cursor();
    assert_eq!(found, Some(Video::from(NOT_IN_PLAYLIST)));

    // Enter outside the field, as in it
    window.press(Named::Enter).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY, NOT_IN_PLAYLIST]
    );
    assert_eq!(window.place(), Place::Search, "the search stays for more");

    // below the picked video, once it is off the playlist again
    window.press(Named::Escape).await;
    window.core.playlist(playlist());
    window.published();
    window.pick(FIRST).await;
    window.click(Action::SearchLibrary.label()).await;
    window
        .press_in(crate::widget::file_search::QUERY, Named::Enter)
        .await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, NOT_IN_PLAYLIST, PLAYING, THIRD, NOT_IN_LIBRARY]
    );
}

#[tokio::test]
async fn the_cursor_of_the_search_goes_round_and_a_second_click_adds() {
    let mut window = Window::in_room().await;
    window.click(Action::SearchLibrary.label()).await;
    let under_cursor = |window: &Window| {
        let found = window.view_model.file_search_widget_state.under_cursor();
        found.expect("a found video")
    };
    let first = under_cursor(&window);

    window.press(Named::ArrowUp).await;
    let last = under_cursor(&window);
    assert_ne!(last, first);
    window.press(Named::ArrowDown).await;
    assert_eq!(under_cursor(&window), first);

    // one click moves the cursor, the next one on the same video adds it
    window.core.playlist(Playlist::default());
    window.published();
    window.send(Click { index: 1 }).await;
    let second = under_cursor(&window);
    assert_ne!(second, first);
    assert_eq!(window.asked(), []);
    window.send(Click { index: 1 }).await;
    assert_eq!(window.asked_playlist(), [second.as_str()]);
}

// every action

/// The actions of the core set the window does not offer yet, by the
/// feature session of `client/ui/PLAN.md` that owns them. Each is a "no",
/// or a "missing", in the table of `client/ui/DESIGN.md` §3.
const NOT_YET: &[(&str, &[Action])] = &[
    ("F2", &[Action::ExtendSelection]),
    (
        "F3",
        &[
            Action::SearchPlaylist,
            Action::GoToPlaying,
            Action::GoToVideo,
        ],
    ),
    ("F4", &[Action::ShowRecentlyAdded, Action::ChooseTimespan]),
    ("F5", &[Action::OpenSavedPlaylists, Action::OpenHelp]),
];

#[tokio::test]
async fn what_the_window_does_not_offer_has_a_session_that_owns_it() {
    let mut window = Window::in_room().await;
    let mut unsupported = Vec::new();
    for action in Action::ALL {
        if window.view_model.perform(*action).err() == Some(Unsupported) {
            unsupported.push(*action);
        }
    }
    let of = |scope: Scope| -> Vec<Action> {
        let of_scope = unsupported.iter().filter(|action| action.scope() == scope);
        of_scope.copied().collect()
    };

    let mut not_yet: Vec<Action> = NOT_YET
        .iter()
        .flat_map(|(_, actions)| *actions)
        .copied()
        .collect();
    let in_order = |action: &Action| Action::ALL.iter().position(|other| other == action);
    not_yet.sort_by_key(in_order);
    assert_eq!(of(Scope::CoreSet), not_yet);

    // none of the TUI's extras is offered, and they need not be
    let extras = Action::ALL
        .iter()
        .filter(|action| action.scope() == Scope::Ratatui);
    assert_eq!(of(Scope::Ratatui), extras.copied().collect::<Vec<_>>());

    // of the ways to move around the window has those of its search, and
    // the way back
    let moved_by = [Action::MoveUp, Action::MoveDown, Action::Back];
    for action in Action::ALL
        .iter()
        .filter(|action| action.scope() == Scope::Movement)
    {
        let offered = !unsupported.contains(action);
        assert_eq!(offered, moved_by.contains(action), "{action:?}");
    }
}

#[tokio::test]
async fn an_action_that_is_not_offered_does_nothing() {
    let mut window = Window::in_room().await;
    for (_, actions) in NOT_YET {
        for action in *actions {
            window.send(*action).await;
        }
    }
    assert_eq!(window.asked(), []);
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn an_action_whose_control_is_in_the_settings_opens_them() {
    let in_settings = [
        Action::JoinRoom,
        Action::OpenSettings,
        Action::OpenLibraryFolders,
        Action::AddLibraryFolder,
        Action::RemoveLibraryFolder,
        Action::SetRelay,
        Action::SetPort,
        Action::ChooseTheme,
    ];
    for action in in_settings {
        let mut window = Window::in_room().await;
        window.send(action).await;
        assert_eq!(window.place(), Place::Settings, "{action:?}");
        assert_eq!(window.asked(), [], "{action:?}");
        assert!(window.shows(Action::RestoreDefaults.label()), "{action:?}");
    }
}
