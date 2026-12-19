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
//!
//! What a message asks of the widgets, a scroll or the focus, is done to
//! the window as it is laid out, and that layout does outlive a message:
//! how far a list is scrolled and which field has the keyboard are kept
//! from one to the next, as in the window.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures::StreamExt;
use futures::future::BoxFuture;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Operation;
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable};
use iced::keyboard::Modifiers;
use iced::keyboard::key::Named;
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::{Id, pane_grid};
use iced::{Font, Rectangle, Size, Task, Theme, Vector};
use iced_test::runtime::user_interface::{Cache, UserInterface as Widgets};
use iced_test::runtime::{self, clipboard, task};
use iced_test::selector::Candidate;
use iced_test::simulator;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::file::{NamedPlaylist, PlaylistBrowser};
use niketsu_core::playlist::handler::PlaylistHandler;
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::{HistorySteps, UserList};
use niketsu_core::ui::{
    Action, CUT_NAME_END, FileDatabaseChange, FileRequest, FileShareChange, Join, LISTED_AT_MOST,
    Listed, NAME, Offered, PlaylistRow, PlaylistStep, ReadyToggle, RestoreDefaults, RoomStatus,
    Scope, SettingsChange, TextField, Timespan, UiState, UserInterfaceEvent, UserMessage, UserRow,
    VideoChange, channel, cut_off_note, not_in_library_note, nothing_listed, port_note,
    sharing_note, video_count,
};
use niketsu_core::user::UserStatus;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;

use crate::config::IcedConfig;
use crate::message::{KeyPress, Message, MessageHandler, PaneResized, ShiftHeld, StateChanged};
use crate::perform::{Place, Unsupported};
use crate::shortcuts::{Key, Section};
use crate::styling::{text_size, theme_named};
use crate::view::{Flags, ViewModel};
use crate::widget::browse::FolderPicked;
use crate::widget::chat::message::MessageInput;
use crate::widget::chat::{self};
use crate::widget::help::{self, HelpSection};
use crate::widget::operation::List;
use crate::widget::playlist::message::{AddVideo, Dragged, OpenContext, Press, Release};
use crate::widget::playlist::{self, LIST as PLAYLIST};
use crate::widget::search::message::{Click, Query, SearchFinished, TimespanChange};
use crate::widget::search::{Found, Search, searches_offered};
use crate::widget::settings::message::{
    FolderInput, PickFolder, PortInput, RemoveFolder, ThemeChange,
};
use crate::widget::settings::{FOLDER, PORT, RELAY, ROOM, USERNAME};

const ME: &str = "alice";
const LOUNGE: &str = "lounge";

const FIRST: &str = "Harbour Lights - 01.mkv";
const PLAYING: &str = "Harbour Lights - 02.mkv";
const THIRD: &str = "Harbour Lights - 03.mkv";
const NOT_IN_LIBRARY: &str = "Lost Reel.mkv";
const LONG: &str = "The Extraordinarily Long Title of a Video That Does Not Fit Into One Row of the Playlist Pane - 01.mkv";
const NOT_IN_PLAYLIST: &str = "Winter Garden.mkv";
/// A video of a saved playlist that is in neither the library nor the
/// playlist.
const SAVED_ONLY: &str = "Night Ferry.mkv";
const MATINEE: &str = "Matinee - 01.mkv";

thread_local! {
    /// What the window of this test wrote down as its own, in order. A
    /// test runs on a thread of its own.
    static SAVED: RefCell<Vec<IcedConfig>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// The folder the dialog of this test answers, in place of the
    /// system's dialog: none, as if it was closed without a pick.
    static PICKED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Asks for a folder as the system's dialog does, and answers this test's.
fn pick_folder() -> BoxFuture<'static, Option<PathBuf>> {
    let picked = PICKED.with_borrow(Clone::clone);
    Box::pin(async move { picked })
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
    UserStatus {
        name: name.into(),
        ready,
        ..Default::default()
    }
}

/// A user who hosts the room.
fn host(name: &str, ready: bool) -> UserStatus {
    UserStatus {
        hosts: true,
        ..user(name, ready)
    }
}

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A video of the library that came into it `age` ago.
fn file(name: &str, age: Duration) -> FileEntry {
    let path = PathBuf::from("/videos/shows").join(name);
    FileEntry::new(name.to_string(), path, Some(SystemTime::now() - age))
}

/// The library. Its videos came one by one: the newest an hour ago, the
/// oldest longer ago than recently added videos go back.
fn library() -> FileStore {
    FileStore::from_iter([
        file(FIRST, 60 * DAY),
        file(PLAYING, 10 * DAY),
        file(THIRD, 3 * DAY),
        file(NOT_IN_PLAYLIST, HOUR),
    ])
}

fn playlist() -> Playlist {
    Playlist::from_iter([FIRST, PLAYING, THIRD, NOT_IN_LIBRARY])
}

/// A playlist saved from `room` under `name`, which holds `videos`.
fn saved_as(room: &str, name: &str, videos: &[&str]) -> NamedPlaylist {
    NamedPlaylist {
        name: name.into(),
        room: room.into(),
        playlist: PlaylistHandler::new(Playlist::from_iter(videos.iter().copied()), None),
    }
}

/// The saved playlists: two of the room the user is in, one of another.
fn saved_playlists() -> PlaylistBrowser {
    PlaylistBrowser::from_iter([
        saved_as(LOUNGE, "2026-11-01_200000.yaml", &[FIRST, PLAYING]),
        saved_as(
            LOUNGE,
            "2026-11-08_200000.yaml",
            &[THIRD, NOT_IN_PLAYLIST, SAVED_ONLY],
        ),
        saved_as("matinee", "2026-10-05_150000.yaml", &[MATINEE]),
    ])
}

/// The size of the window the tests lay out: the one niketsu opens with.
const SIZE: Size = Size::new(1024.0, 768.0);

/// How far off a row may be and still count as shown: what scrolls is
/// placed on whole pixels.
const PIXEL: f32 = 1.0;

/// How many videos [`numbered`] names: more than a list shows at once.
const MANY: usize = 60;

/// The name of one of [`MANY`] videos.
fn numbered(video: usize) -> String {
    format!("Long Run - {video:03}.mkv")
}

/// Where a list is, how far it is scrolled, and where the row is that
/// its selection reaches to.
struct Look {
    list: List,
    scrolling: Option<(Rectangle, Vector)>,
    reached: Option<Rectangle>,
}

impl Look {
    fn at(list: List) -> Self {
        let (scrolling, reached) = (None, None);
        Self {
            list,
            scrolling,
            reached,
        }
    }
}

impl Operation for Look {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(self.list.scroll)) {
            self.scrolling = Some((bounds, translation));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&Id::new(self.list.reached)) {
            self.reached = Some(bounds);
        }
    }
}

/// Whether the field of an id has the keyboard.
struct Focused(Id, bool);

impl Operation for Focused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if id == Some(&self.0) {
            self.1 = state.is_focused();
        }
    }
}

/// The core end of a front end's channels: the test says what core shows,
/// and reads what it is asked for.
struct Core {
    ui: watch::Sender<UiState>,
    events: UnboundedReceiver<UserInterfaceEvent>,
    asked: Vec<UserInterfaceEvent>,
    /// The playlists that are saved, which it reads when it is told to.
    saved: PlaylistBrowser,
}

impl Core {
    fn shows(&mut self, change: impl FnOnce(&mut UiState)) {
        self.ui.send_modify(change);
    }

    /// Takes what the front end asks for. As core does, it shows a change of
    /// the playlist at once, and passes over one that changes nothing. That
    /// the saved playlists are read is not kept as asked for.
    fn answer(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            if let UserInterfaceEvent::PlaylistChange(change) = event.clone() {
                let mut playlist = Playlist::clone(&self.ui.borrow().playlist);
                change.apply(&mut playlist);
                if playlist == *self.ui.borrow().playlist {
                    continue;
                }
                self.shows(|ui| ui.playlist = Arc::new(playlist));
            }
            if let UserInterfaceEvent::ReadSavedPlaylists(_) = event {
                let saved = Arc::new(self.saved.clone());
                self.shows(|ui| ui.saved_playlists = saved);
                continue;
            }
            self.asked.push(event);
        }
    }
}

/// The window and the core behind it.
struct Window {
    view_model: ViewModel,
    core: Core,
    /// What the clipboard holds when the window reads it.
    clipboard: Option<String>,
    /// What the widgets of the window keep from one message to the next:
    /// how far a list is scrolled, which field has the keyboard.
    widgets: Cache,
    renderer: iced::Renderer,
}

impl Window {
    /// The window as it starts with `config`.
    fn started(config: Config) -> Self {
        SAVED.with_borrow_mut(Vec::clear);
        PICKED.take();
        let (model, ui, events) = channel(&config, Offered::default());
        let core = Core {
            ui,
            events,
            asked: Vec::new(),
            saved: PlaylistBrowser::default(),
        };
        let renderer = iced::Renderer::new(Font::DEFAULT, text_size::BODY.into(), None);
        let renderer = futures::executor::block_on(renderer).expect("a renderer without a window");
        let view_model = ViewModel::new(Flags {
            iced_config: IcedConfig::default(),
            save_iced_config: save,
            ui_model: model,
            pick_folder,
        });
        Self {
            view_model,
            core,
            clipboard: None,
            widgets: Cache::default(),
            renderer,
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
        core.shows(|ui| {
            ui.user_list = Arc::new(UserList::new(
                LOUNGE.into(),
                [user(ME, false), host("bob", true), user("carol", false)],
            ))
        });
        core.shows(|ui| {
            ui.room_status = RoomStatus::InRoom {
                name: LOUNGE.into(),
                hosting: false,
            }
        });
        core.shows(|ui| ui.file_database = Arc::new(library()));
        core.shows(|ui| ui.file_database_status = 1.0);
        core.shows(|ui| ui.playlist = Arc::new(playlist()));
        core.shows(|ui| ui.playing_video = Some(Video::from(PLAYING)));
        window.published();
        window
    }

    /// The window of a user whose playlist and library hold [`MANY`]
    /// videos, more than either shows at once, of which `playing` plays.
    /// All came into the library an hour ago.
    async fn with_many(playing: usize) -> Self {
        let mut window = Self::in_room().await;
        let names: Vec<String> = (0..MANY).map(numbered).collect();
        let files = names.iter().map(|name| file(name, HOUR));
        let core = &mut window.core;
        core.shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(files)));
        core.shows(|ui| {
            ui.playlist = Arc::new(Playlist::from_iter(names.iter().map(String::as_str)))
        });
        core.shows(|ui| ui.playing_video = Some(Video::from(numbered(playing).as_str())));
        window.published();
        window
    }

    /// The window of [`in_room`](Self::in_room) once it has read the saved
    /// playlists, as it does when it starts.
    async fn with_saved() -> Self {
        let mut window = Self::in_room().await;
        window.core.saved = saved_playlists();
        window
            .core
            .shows(|ui| ui.saved_playlists = Arc::new(saved_playlists()));
        window.published();
        window
    }

    /// Takes in what core shows, as the window does when it is told.
    fn published(&mut self) {
        let _snap_the_chat = self.told().handle(&mut self.view_model);
    }

    /// What the window is told of what core shows now.
    fn told(&mut self) -> StateChanged {
        self.core.answer();
        StateChanged(self.core.ui.borrow().clone())
    }

    /// Handles `message` as the runtime does: what its task gives is
    /// handled as well, and the clipboard is the one of the test. What
    /// core shows meanwhile is taken in, as the window does when it is told.
    async fn send(&mut self, message: impl Into<Message>) {
        let mut messages = VecDeque::from([message.into()]);
        while let Some(message) = messages.pop_front() {
            let task = message.handle(&mut self.view_model);
            messages.extend(self.run(task).await);
            let task = self.told().handle(&mut self.view_model);
            messages.extend(self.run(task).await);
        }
    }

    /// Does what `task` asks of the runtime, and gives the messages that
    /// come of it.
    async fn run(&mut self, task: Task<Message>) -> Vec<Message> {
        let mut messages = Vec::new();
        let mut asked = task::into_stream(task).unwrap_or_else(|| futures::stream::empty().boxed());
        while let Some(action) = asked.next().await {
            match action {
                runtime::Action::Output(message) => messages.push(message),
                runtime::Action::Clipboard(clipboard::Action::Read { channel, .. }) => {
                    let _ = channel.send(self.clipboard.clone());
                }
                runtime::Action::Widget(mut operation) => self.operate(operation.as_mut()),
                _ => {}
            }
        }
        messages
    }

    /// Lets `operation` go through the widgets of the window as they are
    /// laid out now, and after it the one it says is to follow.
    fn operate(&mut self, operation: &mut dyn Operation) {
        let widgets = std::mem::take(&mut self.widgets);
        let view = self.view_model.view();
        let mut window = Widgets::build(view, SIZE, widgets, &mut self.renderer);
        window.operate(&self.renderer, operation);
        let mut then = operation.finish();
        while let Outcome::Chain(mut next) = then {
            window.operate(&self.renderer, next.as_mut());
            then = next.finish();
        }
        self.widgets = window.into_cache();
    }

    /// Puts the cursor into the field `id`, as a click into it does.
    async fn focus(&mut self, id: &'static str) {
        let focus = iced::widget::operation::focus(Id::new(id));
        assert_eq!(self.run(focus).await.len(), 0);
    }

    /// Whether `list` shows the row its selection reaches to, in full.
    fn shows_reached(&mut self, list: List) -> bool {
        let mut look = Look::at(list);
        self.operate(&mut look);
        let (shown, scrolled) = look.scrolling.expect("the list scrolls in something");
        let row = look.reached.expect("the selection reaches to a row");
        let top = row.y - scrolled.y;
        top >= shown.y - PIXEL && top + row.height <= shown.y + shown.height + PIXEL
    }

    /// Whether the row the selection of `list` reaches to is in its middle.
    fn centres_reached(&mut self, list: List) -> bool {
        let mut look = Look::at(list);
        self.operate(&mut look);
        let (shown, scrolled) = look.scrolling.expect("the list scrolls in something");
        let row = look.reached.expect("the selection reaches to a row");
        (row.center_y() - scrolled.y - shown.center_y()).abs() <= PIXEL
    }

    /// How far `list` is scrolled.
    fn scrolled(&mut self, list: List) -> f32 {
        let mut look = Look::at(list);
        self.operate(&mut look);
        let (_, scrolled) = look.scrolling.expect("the list scrolls in something");
        scrolled.y
    }

    /// Types `query` into the field of `search`, in place of what it holds.
    async fn look_for(&mut self, search: Search, query: &str) {
        let query = query.to_string();
        self.send(Query { search, query }).await;
    }

    /// Clicks the found video at `index` of `search`.
    async fn click_found(&mut self, search: Search, index: usize) {
        self.send(Click { search, index }).await;
    }

    /// The messages of a click on what shows `text`.
    fn clicked(&self, text: &str) -> Vec<Message> {
        let mut ui = simulator(self.view_model.view());
        if let Err(error) = ui.click(text) {
            panic!("{text:?} cannot be clicked: {error}");
        }
        ui.into_messages().collect()
    }

    /// Picks `action` from the list of searches, which sends it. The
    /// simulator finds no text a list to pick from draws, so the pick is
    /// the action the list sends, once the list offers it.
    async fn pick_search(&mut self, action: Action) {
        let plays = self.view_model.playlist_widget_state.plays();
        let offered: Vec<Action> = searches_offered(plays).collect();
        assert!(
            offered.contains(&action),
            "{action:?} is not among {offered:?}"
        );
        self.send(Message::from(action)).await;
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
        self.press_with(key, Modifiers::empty()).await;
    }

    /// A key pressed with Shift held, while no field has the focus.
    async fn press_with_shift(&mut self, key: Named) {
        self.press_with(key, Modifiers::SHIFT).await;
    }

    /// A key pressed with `modifiers` held, while no field has the focus:
    /// the window is told of it as the key its table of shortcuts names.
    async fn press_with(&mut self, key: Named, modifiers: Modifiers) {
        let key = Key::of(&iced::keyboard::Key::Named(key), modifiers);
        let key = key.expect("a key the table of shortcuts names");
        let captured = false;
        self.send(KeyPress { key, captured }).await;
    }

    /// A key of the table of shortcuts, which no field took.
    async fn press_key(&mut self, key: Key) {
        let captured = false;
        self.send(KeyPress { key, captured }).await;
    }

    /// Whether the field `id` has the keyboard.
    fn has_keyboard(&mut self, id: &'static str) -> bool {
        let mut focused = Focused(Id::new(id), false);
        self.operate(&mut focused);
        focused.1
    }

    /// A key a field took, which has the keyboard.
    async fn type_key(&mut self, key: Key) {
        let captured = true;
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
        self.core.answer();
        std::mem::take(&mut self.core.asked)
    }

    /// The playlist as the change makes it that core was last asked for.
    fn asked_playlist(&mut self) -> Vec<String> {
        let asked = self.asked();
        let Some(UserInterfaceEvent::PlaylistChange(_)) = asked.last() else {
            panic!("the last thing asked for is no change of the playlist: {asked:?}");
        };
        let shown = self.core.ui.borrow();
        let playlist = shown.playlist.iter();
        playlist.map(|video| video.as_str().to_string()).collect()
    }

    /// Picks the video `name` of the playlist, as a click on its row does.
    async fn pick(&mut self, name: &str) {
        self.hold(name).await;
        self.send(Release { dragged: false }).await;
    }

    /// Presses the pointer on the video `name` of the playlist, and holds
    /// it there.
    async fn hold(&mut self, name: &str) {
        let video = Video::from(name);
        self.send(Press { video }).await;
    }

    /// Picks the videos of the playlist from the picked one to `name`, as
    /// a click on its row with Shift held does.
    async fn pick_up_to(&mut self, name: &str) {
        self.send(ShiftHeld(true)).await;
        self.pick(name).await;
        self.send(ShiftHeld(false)).await;
    }

    /// Drags the picked videos of the playlist by the video `name`, and
    /// drops them in front of the video at `to`.
    async fn drag(&mut self, name: &str, to: usize) {
        self.hold(name).await;
        self.send(Dragged { to }).await;
        self.send(Release { dragged: true }).await;
    }

    /// Opens the menu of the playlist by a right click on the video `name`.
    async fn open_menu_on(&mut self, name: &str) {
        let video = Video::from(name);
        self.send(OpenContext { video }).await;
    }

    /// The picked videos of the playlist.
    fn picked(&self) -> Vec<String> {
        let picked = self.view_model.playlist_widget_state.picked_videos();
        picked.iter().map(|video| video.as_str().into()).collect()
    }

    /// The found videos of the search of the library that are selected.
    fn found(&self) -> Vec<String> {
        self.found_in(Search::Library)
    }

    /// The found videos of `search` that are selected.
    fn found_in(&self, search: Search) -> Vec<String> {
        let found = self.view_model.search(search).selected();
        found.iter().map(|video| video.as_str().into()).collect()
    }

    /// Every video `search` shows, from the one under its cursor on: the
    /// cursor is moved down through them all, round to where it was.
    async fn all_of(&mut self, search: Search) -> Vec<String> {
        let mut all = Vec::new();
        loop {
            match self.found_in(search).first() {
                Some(video) if !all.contains(video) => all.push(video.clone()),
                _ => return all,
            }
            self.press(Named::ArrowDown).await;
        }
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
async fn the_window_says_the_name_of_the_program() {
    let window = Window::in_room().await;
    assert_eq!(window.texts().first().map(String::as_str), Some(NAME));
}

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

    // one thing is asked for, so that core saves once
    window.click(Action::JoinRoom.label()).await;
    let join = Join {
        username: format!("{ME}x").into(),
        room: format!("{LOUNGE}2").into(),
        password: "secret".into(),
    };
    assert_eq!(window.asked(), [join.into()]);
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn enter_in_a_field_of_the_join_form_joins() {
    let mut window = Window::started(config());
    window.press_in(ROOM, Named::Enter).await;
    let asked = window.asked();
    assert!(
        matches!(asked.first(), Some(UserInterfaceEvent::Join(_))),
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
    let join = Join {
        username: ME.into(),
        room: LOUNGE.into(),
        password: "secret".into(),
    };
    assert_eq!(window.asked(), [join.into()]);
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
    window.core.shows(|ui| ui.config = Arc::new(changed));
    window.published();

    window.click(Action::JoinRoom.label()).await;
    let join = Join {
        username: format!("{ME}x").into(),
        room: "matinee".into(),
        password: "secret".into(),
    };
    assert_eq!(window.asked(), [join.into()]);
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
        Action::Confirm.label(),
        Action::SetJoinOnStart.label(),
        Action::SetKeepSharing.label(),
        Action::ChooseTheme.label(),
        Action::OpenLibraryFolders.title(),
    ];
    for folder in &config.media_dirs {
        expected.extend([folder.as_str(), Action::RemoveLibraryFolder.label()]);
    }
    expected.extend([
        Action::AddLibraryFolder.label(),
        Action::BrowseFolders.label(),
    ]);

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

/// "Confirm" beside the relay and the port takes over what was typed, as
/// Enter in either field does; it is enabled while something typed waits.
#[tokio::test]
async fn confirm_takes_over_the_relay_and_the_port_that_were_typed() {
    let mut window = Window::started(config());
    let confirm = Action::Confirm.label();
    let enabled = |window: &Window| !window.clicked(confirm).is_empty();
    assert!(!enabled(&window), "nothing typed waits");

    window.type_into(RELAY, ".example").await;
    assert!(enabled(&window));
    window.click(confirm).await;
    let relay = SettingsChange {
        relay: format!("{}.example", config().relay),
        ..settings_of(&config())
    };
    assert_eq!(window.asked(), [relay.into()]);
    assert_eq!(window.place(), Place::Settings, "the settings stay open");
    assert!(!enabled(&window), "nothing waits once it is taken over");

    // while the port is not a port nothing is taken over, and its note
    // says why
    window.send(PortInput("77x".into())).await;
    assert!(!enabled(&window));
    assert!(window.shows(port_note("77x").expect("a note").0));

    // Esc drops what was typed: opened again, nothing waits
    window.send(PortInput("7000".into())).await;
    assert!(enabled(&window));
    window.press(Named::Escape).await;
    window.click(Action::OpenSettings.label()).await;
    assert!(!enabled(&window), "Esc dropped what was typed");
    assert_eq!(window.asked(), []);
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
        // and core's note says why
        let (note, _) = port_note(not_a_port).expect("a note");
        assert!(window.shows(note), "{not_a_port:?}");
    }
    window.send(PortInput("7766".into())).await;
    assert!(!window.shows(port_note("").expect("a note").0));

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
    window
        .core
        .shows(|ui| ui.config = Arc::new(changed.clone()));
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
    window
        .core
        .shows(|ui| ui.config = Arc::new(restored.clone()));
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
        let folders = folders.iter().map(ToString::to_string).collect();
        UserInterfaceEvent::from(FileDatabaseChange::ChangeFolders(folders))
    };

    // nothing typed, nothing added
    window.click(Action::AddLibraryFolder.label()).await;
    assert_eq!(window.asked(), []);

    window.type_into(FOLDER, "/new").await;
    window.click(Action::AddLibraryFolder.label()).await;
    let added = ["/videos/shows", "/videos/films", "/new"];
    assert_eq!(window.asked(), [folders(&added)]);
    assert!(window.shows("/new"), "shown ahead of core's answer");

    // Enter in the field adds as well, and the field is empty again;
    // what is added is what was typed, cleaned as core says
    window.type_into(FOLDER, " /b/ ").await;
    window.press_in(FOLDER, Named::Enter).await;
    let added = ["/videos/shows", "/videos/films", "/new", "/b"];
    assert_eq!(window.asked(), [folders(&added)]);
    assert_eq!(window.view_model.settings_widget_state.folder(), "");

    // one that is there already is not added twice
    window.type_into(FOLDER, "/b/").await;
    window.press_in(FOLDER, Named::Enter).await;
    assert_eq!(window.asked(), []);
    assert_eq!(window.view_model.settings_widget_state.folder(), "");

    // the button of the first folder
    window.click(Action::RemoveLibraryFolder.label()).await;
    assert_eq!(window.asked(), [folders(&added[1..])]);
    assert!(!window.shows("/videos/shows"));

    window.send(RemoveFolder(7)).await;
    assert_eq!(window.asked(), [], "no folder is there");
}

#[tokio::test]
async fn a_folder_picked_in_the_dialog_is_added_as_a_typed_one() {
    let mut window = Window::started(config());
    let folders = |folders: &[&str]| {
        let folders = folders.iter().map(ToString::to_string).collect();
        UserInterfaceEvent::from(FileDatabaseChange::ChangeFolders(folders))
    };

    // as core says what is added: without the separator at its end
    PICKED.set(Some(PathBuf::from("/srv/anime/")));
    window.click(Action::BrowseFolders.label()).await;
    let added = ["/videos/shows", "/videos/films", "/srv/anime"];
    assert_eq!(window.asked(), [folders(&added)]);
    assert!(window.shows("/srv/anime"), "shown ahead of core's answer");

    // closed without a pick, or on a folder that is there: nothing
    PICKED.set(None);
    window.click(Action::BrowseFolders.label()).await;
    assert_eq!(window.asked(), []);
    PICKED.set(Some(PathBuf::from("/videos/films")));
    window.click(Action::BrowseFolders.label()).await;
    assert_eq!(window.asked(), []);
    assert_eq!(window.place(), Place::Settings);
}

#[tokio::test]
async fn browse_waits_while_its_dialog_is_open() {
    let mut window = Window::started(config());
    let browse = Action::BrowseFolders.label();
    // the dialog opens and has not answered yet
    let _dialog = window.view_model.perform(Action::BrowseFolders);
    assert_eq!(window.clicked(browse).len(), 0, "disabled");
    window.send(Action::Back).await;
    window.send(Action::OpenSettings).await;
    assert_eq!(window.clicked(browse).len(), 0, "still open");
    // a second one is not opened
    let second = window.view_model.perform(Action::BrowseFolders);
    let second = window.run(second.expect("offered")).await;
    assert_eq!(second.len(), 0);

    window.send(FolderPicked(None)).await;
    assert_eq!(window.clicked(browse).len(), 1, "enabled again");
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn browse_is_listed_in_the_help_of_the_settings() {
    let mut window = Window::in_room().await;
    window.click(Action::OpenHelp.label()).await;
    window.send(HelpSection(Section::Settings)).await;
    let shown = help_texts(&window);
    assert!(shown.contains(&Action::BrowseFolders.label().to_string()));
    assert!(shown.contains(&Action::BrowseFolders.description().to_string()));
}

/// A folder of its own for a test, holding the folders `names`.
fn disk(names: &[&str]) -> (tempfile::TempDir, String) {
    let root = tempfile::tempdir().expect("a folder of its own");
    for name in names {
        std::fs::create_dir_all(root.path().join(name)).expect("a folder in it");
    }
    let path = root.path().display().to_string();
    (root, path)
}

#[tokio::test]
async fn tab_fills_in_the_folders_a_typed_path_goes_on_to() {
    let (_root, base) = disk(&["videos", "video archive", "music"]);
    let archive = format!("{base}/video archive");
    let videos = format!("{base}/videos");
    let mut window = Window::started(config());
    let listed = |window: &Window| -> Vec<String> {
        let fitting = window.view_model.settings_widget_state.fitting();
        fitting.iter().map(|found| found.path.clone()).collect()
    };
    let typed = |window: &Window| window.view_model.settings_widget_state.folder().to_string();

    // as the field says it is typed into: a click into a long path puts
    // the cursor in its middle
    window.send(FolderInput(format!("{base}/vid"))).await;
    assert_eq!(listed(&window), [archive.clone(), videos.clone()]);

    window.focus(FOLDER).await;
    window.press(Named::Tab).await;
    assert_eq!(typed(&window), archive);
    window.press(Named::Tab).await;
    assert_eq!(typed(&window), videos);
    window.press(Named::Tab).await;
    assert_eq!(typed(&window), archive, "round, to the first");
    assert_eq!(listed(&window), [archive.clone(), videos.clone()]);

    // a click on one fills it in as well, and Enter adds it as it reads
    window.send(PickFolder(1)).await;
    assert_eq!(typed(&window), videos);
    window.press_in(FOLDER, Named::Enter).await;
    let added = ["/videos/shows", "/videos/films", videos.as_str()];
    let folders = added.iter().map(ToString::to_string).collect();
    assert_eq!(
        window.asked(),
        [FileDatabaseChange::ChangeFolders(folders).into()]
    );
    assert!(listed(&window).is_empty());
}

#[tokio::test]
async fn tab_fills_in_a_folder_only_in_the_field_of_the_folders() {
    let (_root, base) = disk(&["videos"]);
    let mut window = Window::started(config());
    window.send(FolderInput(format!("{base}/v"))).await;
    window.focus(RELAY).await;
    window.press(Named::Tab).await;
    let typed = window.view_model.settings_widget_state.folder();
    assert_eq!(typed, format!("{base}/v"));
}

#[tokio::test]
async fn a_path_nothing_fits_lists_nothing() {
    let (_root, base) = disk(&["videos"]);
    let mut window = Window::started(config());
    window.send(FolderInput(format!("{base}/videos/"))).await;
    assert!(window.view_model.settings_widget_state.fitting().is_empty());
}

#[tokio::test]
async fn a_theme_is_written_down_when_it_is_picked() {
    let mut window = Window::started(config());
    window.send(ThemeChange(theme_named("Light"))).await;
    let themes: Vec<Theme> = saved().into_iter().map(|own| own.theme).collect();
    assert_eq!(themes, [theme_named("Light")]);
    assert_eq!(window.view_model.iced_config.theme, theme_named("Light"));
    assert_eq!(window.asked(), [], "a theme is the window's own");
}

#[tokio::test]
async fn restore_defaults_asks_core_and_takes_the_first_theme() {
    let mut window = Window::started(config());
    window.send(ThemeChange(theme_named("Light"))).await;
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
async fn a_name_too_long_for_its_row_ends_in_the_dots_and_a_short_one_is_whole() {
    let mut window = Window::in_room().await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, LONG, NOT_IN_LIBRARY])));
    window.published();
    assert!(window.shows(FIRST));
    assert!(window.shows(NOT_IN_LIBRARY));
    assert!(!window.shows(LONG), "too long for half of the window");
    let said = window.texts();
    let cut = said.iter().find(|shown| shown.ends_with(CUT_NAME_END));
    let cut = cut
        .expect("the long name, cut")
        .trim_end_matches(CUT_NAME_END);
    assert!(LONG.starts_with(cut) && cut.len() > FIRST.len(), "{cut:?}");
    assert_eq!(cut, cut.trim_end(), "no space of the name before the dots");
}

/// The picked video's name is shown in full by its key; it is left by the
/// key again.
#[tokio::test]
async fn the_name_of_the_picked_video_is_shown_in_full() {
    let mut window = Window::in_room().await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, LONG, NOT_IN_LIBRARY])));
    window.published();
    // with nothing picked there is nothing to show
    window.press_key(Key::CTRL_I).await;
    assert_eq!(window.place(), Place::Window);

    window.pick(LONG).await;
    window.press_key(Key::CTRL_I).await;
    assert_eq!(window.place(), Place::FullName);
    assert!(window.shows(LONG));
    window.press_key(Key::CTRL_I).await;
    assert_eq!(window.place(), Place::Window);
    assert_eq!(window.picked(), [LONG]);
}

#[tokio::test]
async fn the_playlist_says_once_how_many_of_its_videos_are_not_in_the_library() {
    let mut window = Window::in_room().await;
    let (note, _) = not_in_library_note(window.view_model.playlist_widget_state.rows())
        .expect("a video that is not in the library");
    assert_eq!(note, "1 not in your library");
    assert!(window.shows(&note), "beside the heading");
    // the row has its mark and no words
    assert!(window.shows(PlaylistRow::NOT_IN_LIBRARY_MARK));
    assert!(!window.shows(PlaylistRow::NOT_IN_LIBRARY));

    // beside the note of sharing
    window.core.shows(|ui| ui.video_share = true);
    window.published();
    assert!(window.shows(&note));
    let (sharing, _) = sharing_note(true).expect("a note while sharing");
    assert!(window.shows(sharing));

    // a playlist whose videos are all in the library says nothing of it
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, PLAYING])));
    window.published();
    let said = window.texts();
    let noted = |shown: &String| shown.contains(PlaylistRow::NOT_IN_LIBRARY);
    assert!(!said.iter().any(noted), "{said:?}");
    assert!(!window.shows(PlaylistRow::NOT_IN_LIBRARY_MARK));
}

#[tokio::test]
async fn the_controls_of_the_window_ask_core() {
    let mut window = Window::in_room().await;
    window.click(Action::ShareVideo.label()).await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);

    window.core.shows(|ui| ui.video_share = true);
    window.published();
    assert!(!window.shows(Action::ShareVideo.label()));
    window.click(Action::StopSharing.label()).await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);

    // a video the user has no file of is nothing to share, and neither
    // is no video; what is shared already can still be stopped
    window.core.shows(|ui| ui.video_share = false);
    window
        .core
        .shows(|ui| ui.playing_video = Some(Video::from(NOT_IN_LIBRARY)));
    window.published();
    assert_eq!(window.clicked(Action::ShareVideo.label()).len(), 0);
    window.core.shows(|ui| ui.playing_video = None);
    window.published();
    assert_eq!(window.clicked(Action::ShareVideo.label()).len(), 0);
    window.core.shows(|ui| ui.video_share = true);
    window.published();
    window.click(Action::StopSharing.label()).await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);

    window.click(Action::RescanLibrary.label()).await;
    assert_eq!(window.asked(), [FileDatabaseChange::StartUpdate.into()]);
    window.core.shows(|ui| ui.file_database_status = 0.4);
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
    window
        .core
        .shows(|ui| ui.user_list = Arc::new(UserList::new(LOUNGE.into(), users)));
    window.published();
    assert_eq!(marks(&window, ME), [UserRow::YOU]);
    assert!(marks(&window, "bob").is_empty());
    assert_eq!(marks(&window, "carol"), [UserRow::HOST]);

    // and then this user
    let users = [host(ME, false), user("bob", true), user("carol", false)];
    window
        .core
        .shows(|ui| ui.user_list = Arc::new(UserList::new(LOUNGE.into(), users)));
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
    window
        .core
        .shows(|ui| ui.user_list = Arc::new(UserList::new(LOUNGE.into(), users)));
    window
        .core
        .shows(|ui| ui.playing_video = Some(Video::from(NOT_IN_LIBRARY)));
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
    assert_eq!(window.asked(), [ReadyToggle.into()]);

    // a space typed into a field is text
    window.type_key(Key::SPACE).await;
    assert_eq!(window.asked(), []);

    let lie_on_the_window = [
        Action::OpenSettings,
        Action::SearchLibrary,
        Action::ShowRecentlyAdded,
        Action::OpenSavedPlaylists,
        Action::OpenHelp,
    ];
    for open in lie_on_the_window {
        match open {
            Action::OpenSettings | Action::OpenHelp => window.click(open.label()).await,
            _ => window.pick_search(open).await,
        }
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
    window.open_menu_on(THIRD).await;
    assert_eq!(window.place(), Place::VideoMenu);
    assert!(window.shows(THIRD), "the menu says what it is about");
    window.click(Action::Play.label()).await;
    let played = VideoChange {
        video: Video::from(THIRD),
    };
    assert_eq!(window.asked(), [played.into()]);
    assert_eq!(window.place(), Place::Window);

    window.open_menu_on(FIRST).await;
    window.click(Action::Remove.label()).await;
    assert_eq!(window.asked_playlist(), [PLAYING, THIRD, NOT_IN_LIBRARY]);
    assert_eq!(window.place(), Place::Window);
    assert!(!window.shows(FIRST));

    // a right click picks the video it is on, and Back leaves it picked
    window.open_menu_on(THIRD).await;
    window.click(Action::Back.label()).await;
    assert_eq!(window.place(), Place::Window);
    assert_eq!(window.picked(), [THIRD]);
    assert_eq!(window.asked(), []);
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
    // in front of the first
    window.drag(THIRD, 0).await;
    assert_eq!(
        window.asked_playlist(),
        [THIRD, FIRST, PLAYING, NOT_IN_LIBRARY]
    );
    assert_eq!(window.picked(), [THIRD], "the press picked it");
    // behind the last
    window.drag(THIRD, 4).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, NOT_IN_LIBRARY, THIRD]
    );
    // down by one: in front of the video two places on
    window.drag(FIRST, 2).await;
    assert_eq!(
        window.asked_playlist(),
        [PLAYING, FIRST, NOT_IN_LIBRARY, THIRD]
    );
    // dropped where it is, and a video that is gone: nothing
    window.drag(PLAYING, 0).await;
    window.drag(PLAYING, 1).await;
    window.drag("Gone.mkv", 0).await;
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn a_second_press_soon_after_the_first_plays_the_video() {
    let mut window = Window::in_room().await;
    window.pick(THIRD).await;
    assert_eq!(window.asked(), [], "one click picks");
    window.pick(THIRD).await;
    let played = VideoChange {
        video: Video::from(THIRD),
    };
    assert_eq!(window.asked(), [played.into()]);

    // on another video it is a first press again, with Shift held it
    // selects, and a drag is no click
    window.pick(FIRST).await;
    window.pick_up_to(FIRST).await;
    window.drag(PLAYING, 1).await;
    window.pick(PLAYING).await;
    assert_eq!(window.asked(), []);
}

// several videos of the playlist

#[tokio::test]
async fn shift_and_a_click_pick_the_videos_up_to_the_clicked_one() {
    let mut window = Window::in_room().await;
    // nothing picked: the clicked video is the first
    window.pick_up_to(PLAYING).await;
    assert_eq!(window.picked(), [PLAYING]);

    window.pick_up_to(NOT_IN_LIBRARY).await;
    assert_eq!(window.picked(), [PLAYING, THIRD, NOT_IN_LIBRARY]);
    // from the picked video again, this time upwards
    window.pick_up_to(FIRST).await;
    assert_eq!(window.picked(), [FIRST, PLAYING]);

    // a click without Shift picks one video
    window.pick(THIRD).await;
    assert_eq!(window.picked(), [THIRD]);
    assert_eq!(window.asked(), [], "picking asks for nothing");
}

#[tokio::test]
async fn shift_and_an_arrow_take_the_next_video_that_way_in() {
    let mut window = Window::in_room().await;
    window.press_with_shift(Named::ArrowDown).await;
    assert!(
        window.picked().is_empty(),
        "nothing picked, nothing taken in"
    );

    window.pick(PLAYING).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.picked(), [PLAYING, THIRD]);
    window.press_with_shift(Named::ArrowUp).await;
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD]);
    window.press_with_shift(Named::ArrowUp).await;
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD], "no row above");
    window.press_with_shift(Named::ArrowDown).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY]);

    // not while the key is typed into a field, and not below a modal
    window.pick(FIRST).await;
    window.type_key(Key::SHIFT_DOWN).await;
    window.click(Action::OpenSettings.label()).await;
    window.press_with_shift(Named::ArrowDown).await;
    window.press(Named::Escape).await;
    assert_eq!(window.picked(), [FIRST]);
}

#[tokio::test]
async fn several_picked_videos_are_removed_together() {
    let mut window = Window::in_room().await;
    window.pick(PLAYING).await;
    window.pick_up_to(THIRD).await;
    window.send(Action::Remove).await;
    assert_eq!(window.asked_playlist(), [FIRST, NOT_IN_LIBRARY]);
    assert!(window.picked().is_empty(), "what is gone is picked no more");
}

#[tokio::test]
async fn of_several_picked_videos_the_one_under_the_cursor_plays() {
    let mut window = Window::in_room().await;
    window.pick(THIRD).await;
    window.pick_up_to(FIRST).await;
    window.send(Action::Play).await;
    let played = VideoChange {
        video: Video::from(THIRD),
    };
    assert_eq!(window.asked(), [played.into()]);
}

#[tokio::test]
async fn several_picked_videos_are_dragged_together() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.pick_up_to(PLAYING).await;

    // by either of them, behind the last video
    window.drag(PLAYING, 4).await;
    assert_eq!(
        window.asked_playlist(),
        [THIRD, NOT_IN_LIBRARY, FIRST, PLAYING]
    );
    assert_eq!(window.picked(), [FIRST, PLAYING], "picked where they are");

    // and back up by one place
    window.drag(FIRST, 1).await;
    assert_eq!(
        window.asked_playlist(),
        [THIRD, FIRST, PLAYING, NOT_IN_LIBRARY]
    );

    // by a video that is none of them, that one alone
    window.drag(THIRD, 4).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, NOT_IN_LIBRARY, THIRD]
    );
    assert_eq!(window.picked(), [THIRD]);
}

#[tokio::test]
async fn a_click_on_one_of_several_picked_videos_picks_it_alone() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.pick_up_to(THIRD).await;

    // while the press lasts they stay picked: it may become a drag
    window.hold(PLAYING).await;
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD]);
    window.send(Release { dragged: false }).await;
    assert_eq!(window.picked(), [PLAYING]);
    assert_eq!(window.asked(), []);

    // a drag that ends where it began leaves them picked
    window.pick_up_to(THIRD).await;
    window.hold(PLAYING).await;
    window.send(Release { dragged: true }).await;
    assert_eq!(window.picked(), [PLAYING, THIRD]);
}

#[tokio::test]
async fn the_menu_of_several_videos_removes_them_and_plays_none() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.pick_up_to(THIRD).await;
    window.open_menu_on(PLAYING).await;
    assert_eq!(window.place(), Place::VideoMenu);
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD]);
    assert!(window.shows("3 videos"), "the menu says what it is about");

    // one video is played: several have no button for it
    let clicked = window.clicked(Action::Play.label());
    let performs = |message: &Message| matches!(message, Message::Perform(_));
    assert!(!clicked.iter().any(performs), "{clicked:?}");
    window.send(Action::Play).await;
    assert_eq!(window.asked(), []);
    assert_eq!(window.place(), Place::VideoMenu);

    window.click(Action::Remove.label()).await;
    assert_eq!(window.asked_playlist(), [NOT_IN_LIBRARY]);
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn a_right_click_next_to_the_picked_videos_picks_the_one_it_is_on() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.pick_up_to(PLAYING).await;
    window.open_menu_on(NOT_IN_LIBRARY).await;
    assert_eq!(window.picked(), [NOT_IN_LIBRARY]);
    assert!(!window.shows("2 videos"));
    window.click(Action::Remove.label()).await;
    assert_eq!(window.asked_playlist(), [FIRST, PLAYING, THIRD]);
}

#[tokio::test]
async fn picked_videos_stay_picked_while_they_lie_together() {
    let mut window = Window::in_room().await;
    window.pick(THIRD).await;
    window.pick_up_to(PLAYING).await;

    // the room adds a video in front of them, and moves them
    let moved = [NOT_IN_PLAYLIST, FIRST, NOT_IN_LIBRARY, PLAYING, THIRD];
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter(moved)));
    window.published();
    assert_eq!(window.picked(), [PLAYING, THIRD]);

    // a video comes between them: only the one under the cursor is one
    // the user picked for certain
    let between = [PLAYING, NOT_IN_PLAYLIST, THIRD];
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter(between)));
    window.published();
    assert_eq!(window.picked(), [THIRD]);

    // one of them is gone
    window.pick_up_to(PLAYING).await;
    assert_eq!(window.picked(), [PLAYING, NOT_IN_PLAYLIST, THIRD]);
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([PLAYING, THIRD])));
    window.published();
    assert_eq!(window.picked(), [THIRD]);

    // and then the one under the cursor
    window.pick_up_to(PLAYING).await;
    window.open_menu_on(PLAYING).await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([PLAYING])));
    window.published();
    assert!(window.picked().is_empty());
    assert_eq!(window.place(), Place::Window, "a menu of nothing closes");
}

#[tokio::test]
async fn a_picked_video_stays_picked_where_the_playlist_moves_it() {
    let mut window = Window::in_room().await;
    window.pick(THIRD).await;
    assert_eq!(window.view_model.playlist_widget_state.picked(), Some(2));

    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([THIRD, FIRST])));
    window.published();
    assert_eq!(window.view_model.playlist_widget_state.picked(), Some(0));

    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST])));
    window.published();
    assert_eq!(window.view_model.playlist_widget_state.picked(), None);
}

#[tokio::test]
async fn a_video_from_outside_lands_at_the_end_with_none_picked() {
    let mut window = Window::in_room().await;
    // a file dropped on the window, by its name
    let dropped = Video::of_file(Path::new("/downloads/Dropped.mkv")).expect("a video");
    window.send(AddVideo(dropped)).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY, "Dropped.mkv"]
    );

    // an empty clipboard, and a paste below a modal
    window.clipboard = None;
    window.send(Action::AddFromClipboard).await;
    window.clipboard = Some("Other.mkv".into());
    window.click(Action::OpenSettings.label()).await;
    window.send(Action::AddFromClipboard).await;
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn del_removes_the_picked_videos_and_the_key_to_paste_adds_from_the_clipboard() {
    let mut window = Window::in_room().await;
    window.pick(PLAYING).await;
    window.pick_up_to(THIRD).await;
    window.press(Named::Delete).await;
    assert_eq!(window.asked_playlist(), [FIRST, NOT_IN_LIBRARY]);

    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, NOT_IN_LIBRARY])));
    window.published();
    window.pick(FIRST).await;
    window.clipboard = Some("Pasted.mkv".into());
    let (key, captured) = (Key::PASTE, false);
    window.send(KeyPress { key, captured }).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, "Pasted.mkv", NOT_IN_LIBRARY]
    );

    // both are a field's while it has the keyboard, and neither reaches
    // the playlist below what lies on the window
    window.type_key(Key::DEL).await;
    window.type_key(Key::PASTE).await;
    window.click(Action::OpenSettings.label()).await;
    window.press(Named::Delete).await;
    window.send(KeyPress { key, captured }).await;
    assert_eq!(window.asked(), []);
    assert_eq!(window.picked(), [FIRST]);
}

// the cursor of the playlist

#[tokio::test]
async fn up_and_down_move_the_cursor_of_the_playlist() {
    let mut window = Window::in_room().await;
    window.press(Named::ArrowDown).await;
    assert_eq!(window.picked(), [FIRST], "without a cursor, the first");
    window.press(Named::ArrowDown).await;
    assert_eq!(window.picked(), [PLAYING]);
    window.press(Named::ArrowUp).await;
    window.press(Named::ArrowUp).await;
    assert_eq!(
        window.picked(),
        [NOT_IN_LIBRARY],
        "from the first to the last"
    );
    window.press(Named::ArrowDown).await;
    assert_eq!(window.picked(), [FIRST], "and from the last to the first");

    // a cursor that moves leaves the videos picked with it
    window.pick_up_to(THIRD).await;
    assert_eq!(window.picked(), [FIRST, PLAYING, THIRD]);
    window.press(Named::ArrowDown).await;
    assert_eq!(window.picked(), [PLAYING]);
    assert_eq!(window.asked(), [], "moving asks for nothing");

    // the video under the cursor is the one acted on
    window.send(Action::Remove).await;
    assert_eq!(window.asked_playlist(), [FIRST, THIRD, NOT_IN_LIBRARY]);
}

#[tokio::test]
async fn a_click_on_the_video_a_key_moved_to_is_the_first_on_it() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.press(Named::ArrowDown).await;
    window.pick(PLAYING).await;
    assert_eq!(window.asked(), [], "one click plays nothing");
    window.pick(PLAYING).await;
    let played = VideoChange {
        video: Video::from(PLAYING),
    };
    assert_eq!(window.asked(), [played.into()]);
}

#[tokio::test]
async fn up_and_down_are_not_the_playlists_while_a_field_has_the_keyboard() {
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;

    // the field of the chat takes what is typed, and no arrow up or down
    window.focus(chat::MESSAGE).await;
    window.press(Named::ArrowDown).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.picked(), [FIRST]);
    window.press(Named::ArrowUp).await;
    assert_eq!(window.picked(), [FIRST]);

    // nor below a modal
    let mut window = Window::in_room().await;
    window.pick(FIRST).await;
    window.click(Action::OpenSettings.label()).await;
    window.press(Named::ArrowDown).await;
    window.press(Named::ArrowUp).await;
    window.press(Named::ArrowUp).await;
    assert_eq!(window.picked(), [FIRST]);
}

#[tokio::test]
async fn the_playlist_scrolls_to_the_video_a_key_moved_to() {
    let mut window = Window::with_many(0).await;
    assert_eq!(window.scrolled(PLAYLIST), 0.0);

    // down video by video: each shows while the cursor is on it
    for video in 0..MANY {
        window.press(Named::ArrowDown).await;
        assert_eq!(window.picked(), [numbered(video)]);
        assert!(window.shows_reached(PLAYLIST), "video {video}");
    }
    let end = window.scrolled(PLAYLIST);
    assert!(end > 0.0, "the playlist is longer than its pane");

    // the playlist moves only when the cursor leaves what it shows
    window.press(Named::ArrowUp).await;
    assert_eq!(window.scrolled(PLAYLIST), end);

    // from the last video round to the first, and back
    window.press(Named::ArrowDown).await;
    window.press(Named::ArrowDown).await;
    assert_eq!(window.picked(), [numbered(0)]);
    assert_eq!(window.scrolled(PLAYLIST), 0.0);
    window.press(Named::ArrowUp).await;
    assert_eq!(window.scrolled(PLAYLIST), end);
}

#[tokio::test]
async fn the_playlist_scrolls_to_a_video_taken_into_the_selection() {
    let mut window = Window::with_many(0).await;
    window.pick(&numbered(0)).await;
    for taken_in in 1..MANY {
        window.press_with_shift(Named::ArrowDown).await;
        assert!(window.shows_reached(PLAYLIST), "video {taken_in}");
    }
    assert_eq!(window.picked().len(), MANY);
    assert!(window.scrolled(PLAYLIST) > 0.0);
}

#[tokio::test]
async fn the_playlist_goes_to_the_playing_video() {
    let playing = MANY / 2;
    let mut window = Window::with_many(playing).await;
    window.pick_search(Action::GoToPlaying).await;
    assert_eq!(window.picked(), [numbered(playing)]);
    assert!(window.centres_reached(PLAYLIST));
    assert_eq!(window.asked(), [], "going to a video asks for nothing");

    // nothing of the playlist plays: there is nowhere to go, and the list
    // of searches does not offer it
    for elsewhere in [None, Some(Video::from(NOT_IN_PLAYLIST))] {
        window.core.shows(|ui| ui.playing_video = elsewhere);
        window.published();
        let plays = window.view_model.playlist_widget_state.plays();
        assert!(!searches_offered(plays).any(|offered| offered == Action::GoToPlaying));
        window.send(Action::GoToPlaying).await;
        assert_eq!(window.picked(), [numbered(playing)]);
    }
}

/// When the room moves on to another video, the playlist scrolls to it and
/// leaves the cursor where it was. Core telling the window of the same
/// video again scrolls nothing.
#[tokio::test]
async fn the_playlist_scrolls_to_a_video_that_starts_playing() {
    let mut window = Window::with_many(0).await;
    assert_eq!(window.scrolled(PLAYLIST), 0.0);

    let next = MANY - 10;
    window
        .core
        .shows(|ui| ui.playing_video = Some(Video::from(numbered(next).as_str())));
    let told = window.told();
    window.send(told).await;
    assert!(window.shows_reached(playlist::PLAYING));
    assert!(window.scrolled(PLAYLIST) > 0.0);
    assert_eq!(window.picked(), Vec::<String>::new(), "the cursor stays");

    // scrolled back by the user, the playlist stays there
    let top = AbsoluteOffset { x: 0.0, y: 0.0 };
    let back = iced::widget::operation::scroll_to(Id::new(PLAYLIST.scroll), top);
    let _scrolled = window.run(back).await;
    assert_eq!(window.scrolled(PLAYLIST), 0.0);
    window
        .core
        .shows(|ui| ui.playing_video = Some(Video::from(numbered(next).as_str())));
    let told = window.told();
    window.send(told).await;
    assert_eq!(window.scrolled(PLAYLIST), 0.0);
}

// the search of the library

#[tokio::test]
async fn a_found_name_too_long_for_its_row_ends_in_the_dots() {
    let mut window = Window::in_room().await;
    let longest = [LONG, LONG].join(" ");
    let library = library();
    let library = library.iter().cloned().chain([file(&longest, HOUR)]);
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(library)));
    window.published();
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "extra").await;
    assert_eq!(window.found(), [longest.as_str()]);
    assert!(!window.shows(&longest), "too long for the window");
    let said = window.texts();
    let cut = said.iter().find(|shown| shown.ends_with(CUT_NAME_END));
    let cut = cut
        .expect("the found name, cut")
        .trim_end_matches(CUT_NAME_END);
    assert!(
        longest.starts_with(cut) && cut.len() > LONG.len(),
        "{cut:?}"
    );
}

/// The key over a found name shows it whole, on the search; leaving it
/// leads back to the search as it was, with the keyboard in its field.
#[tokio::test]
async fn a_found_name_is_shown_in_full_on_the_search() {
    let mut window = Window::in_room().await;
    let longest = [LONG, LONG].join(" ");
    let library = library();
    let library = library.iter().cloned().chain([file(&longest, HOUR)]);
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(library)));
    window.published();
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "extra").await;
    let field = Search::Library.query().expect("a field");
    assert!(window.has_keyboard(field));

    window.press_key(Key::CTRL_I).await;
    assert_eq!(window.place(), Place::FullName);
    assert!(window.shows(Action::ShowFullName.label()));
    assert!(window.shows(&longest), "the whole name");
    assert!(!window.has_keyboard(field), "nothing typed goes beneath it");

    window.press(Named::Escape).await;
    assert_eq!(window.place(), Place::Search(Search::Library));
    assert_eq!(window.found(), [longest.as_str()]);
    assert!(window.has_keyboard(field));
    assert_eq!(window.asked(), []);
}

/// Every search shows the name under its cursor in full, and is open
/// again once that is left.
#[tokio::test]
async fn every_search_shows_the_name_under_its_cursor_in_full() {
    let mut window = Window::with_saved().await;
    let searches = [
        Search::Library,
        Search::Playlist,
        Search::Recent,
        Search::Saved,
    ];
    for search in searches {
        window.pick_search(search.opens()).await;
        let name = window.view_model.search(search).name_under_cursor();
        let name = name.expect("a row under the cursor");

        window.press_key(Key::CTRL_I).await;
        assert_eq!(window.place(), Place::FullName, "{search:?}");
        assert_eq!(window.view_model.full_name.as_deref(), Some(name.as_str()));

        window.press_key(Key::CTRL_I).await;
        assert_eq!(window.place(), Place::Search(search));
        window.press(Named::Escape).await;
    }
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn a_found_video_lands_below_the_picked_one_or_at_the_end() {
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchLibrary).await;
    assert_eq!(window.place(), Place::Search(Search::Library));
    assert_eq!(window.found().len(), 1, "all videos are found");

    window.look_for(Search::Library, "winter").await;
    assert_eq!(window.found(), [NOT_IN_PLAYLIST]);

    // Enter outside the field, as in it
    window.press(Named::Enter).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY, NOT_IN_PLAYLIST]
    );
    assert_eq!(
        window.place(),
        Place::Window,
        "the search has done its part"
    );

    // below the picked video, once it is off the playlist again
    window.core.shows(|ui| ui.playlist = Arc::new(playlist()));
    window.published();
    window.pick(FIRST).await;
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "winter").await;
    let field = Search::Library.query().expect("a field");
    window.press_in(field, Named::Enter).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, NOT_IN_PLAYLIST, PLAYING, THIRD, NOT_IN_LIBRARY]
    );
}

#[tokio::test]
async fn the_cursor_of_the_search_goes_round_and_a_second_click_adds() {
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchLibrary).await;
    let under_cursor = |window: &Window| {
        let found = window.found();
        assert_eq!(found.len(), 1, "one found video under the cursor");
        found[0].clone()
    };
    let first = under_cursor(&window);

    window.press(Named::ArrowUp).await;
    let last = under_cursor(&window);
    assert_ne!(last, first);
    window.press(Named::ArrowDown).await;
    assert_eq!(under_cursor(&window), first);

    // one click moves the cursor, the next one on the same video adds it
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::default()));
    window.published();
    window.click_found(Search::Library, 1).await;
    let second = under_cursor(&window);
    assert_ne!(second, first);
    assert_eq!(window.asked(), []);
    window.click_found(Search::Library, 1).await;
    assert_eq!(window.asked_playlist(), [second.as_str()]);
}

#[tokio::test]
async fn several_found_videos_are_added_together() {
    let mut window = Window::in_room().await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, "Other.mkv"])));
    window.published();
    window.pick(FIRST).await;
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "harbour").await;
    assert_eq!(window.found().len(), 1);

    // Shift and a click select up to the clicked video
    window.click_found(Search::Library, 0).await;
    window.send(ShiftHeld(true)).await;
    window.click_found(Search::Library, 2).await;
    window.send(ShiftHeld(false)).await;
    let found = window.found();
    assert_eq!(found.len(), 3);
    assert_eq!(window.asked(), [], "selecting asks for nothing");

    // below the picked video, in the order they were found; the one the
    // playlist holds stays where it is
    window.click(Action::AddToPlaylist.label()).await;
    let mut expected = vec![FIRST];
    expected.extend(
        found
            .iter()
            .map(String::as_str)
            .filter(|name| *name != FIRST),
    );
    expected.push("Other.mkv");
    assert_eq!(window.asked_playlist(), expected);
}

#[tokio::test]
async fn shift_and_an_arrow_take_the_next_found_video_that_way_in() {
    let mut window = Window::in_room().await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::default()));
    window.published();
    window.pick_search(Action::SearchLibrary).await;
    window.press_with_shift(Named::ArrowDown).await;
    let found = window.found();
    assert_eq!(found.len(), 2);

    // a cursor that moves leaves them
    window.press(Named::ArrowDown).await;
    assert_eq!(window.found(), [found[1].as_str()]);
    window.press_with_shift(Named::ArrowUp).await;
    assert_eq!(window.found(), found, "taken in from below");
    window.press(Named::ArrowUp).await;

    // Enter adds them, and the search closes
    window.press_with_shift(Named::ArrowDown).await;
    window.press(Named::Enter).await;
    assert_eq!(window.asked_playlist(), found);
    assert_eq!(window.place(), Place::Window);
    window.pick_search(Action::SearchLibrary).await;

    // what a new search finds is not selected with what the last one found
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.found().len(), 2);
    window.look_for(Search::Library, "harbour").await;
    assert_eq!(window.found().len(), 1);
}

#[tokio::test]
async fn a_search_shows_what_core_gives_of_what_it_found_and_no_less() {
    let mut window = Window::in_room().await;
    let more = LISTED_AT_MOST + 50;
    let files = (0..more).map(|video| file(&numbered(video), HOUR));
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(files)));
    window.published();

    // with nothing typed every video is found
    window.pick_search(Action::SearchLibrary).await;
    window.click_found(Search::Library, 0).await;
    window.send(ShiftHeld(true)).await;
    window
        .click_found(Search::Library, LISTED_AT_MOST - 1)
        .await;
    window.send(ShiftHeld(false)).await;
    assert_eq!(window.found().len(), LISTED_AT_MOST);
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(
        window.found().len(),
        LISTED_AT_MOST,
        "there is no row below"
    );

    // the search says that there is more, until it finds fewer
    let (cut_off, _) = cut_off_note(LISTED_AT_MOST).expect("a note");
    assert!(window.shows(&cut_off));
    window.look_for(Search::Library, &numbered(7)).await;
    assert_eq!(window.found(), [numbered(7)]);
    assert!(!window.shows(&cut_off));
}

#[tokio::test]
async fn a_search_that_found_nothing_says_so() {
    let mut window = Window::in_room().await;
    let (nothing, _) = nothing_listed(Listed::Found);
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "qqqqqq").await;
    assert_eq!(window.found(), [""; 0]);
    assert!(window.shows(nothing));

    window.look_for(Search::Library, "").await;
    assert!(!window.found().is_empty());
    assert!(!window.shows(nothing));
}

// the search of the playlist

#[tokio::test]
async fn an_answer_to_an_earlier_search_that_comes_last_is_not_shown() {
    let search = Search::Playlist;
    let mut window = Window::in_room().await;
    // asked when it opened, and asked again for "lost"
    window.pick_search(Action::SearchPlaylist).await;
    window.look_for(search, "lost").await;
    assert_eq!(window.found_in(search), [NOT_IN_LIBRARY]);

    // the answer to its opening, for the same words as now, comes last
    window.look_for(search, "").await;
    let stale = SearchFinished {
        search,
        asked: 1,
        results: vec![Found::video(THIRD.into(), Vec::new())],
    };
    window.send(stale).await;
    assert_eq!(window.found_in(search), [FIRST]);
}

#[tokio::test]
async fn a_video_found_in_the_playlist_is_gone_to() {
    let search = Search::Playlist;
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchPlaylist).await;
    assert_eq!(window.place(), Place::Search(search));
    assert_eq!(window.found_in(search), [FIRST], "all are found, in order");

    window.look_for(search, "lost").await;
    assert_eq!(window.found_in(search), [NOT_IN_LIBRARY]);
    window.click(Action::GoToVideo.label()).await;
    assert_eq!(
        window.place(),
        Place::Window,
        "the search has done its part"
    );
    assert_eq!(window.picked(), [NOT_IN_LIBRARY]);

    // by Enter in the field
    window.pick_search(Action::SearchPlaylist).await;
    assert_eq!(
        window.found_in(search),
        [FIRST],
        "opened anew, as in the TUI"
    );
    window.look_for(search, "03").await;
    let field = search.query().expect("a field");
    window.press_in(field, Named::Enter).await;
    assert_eq!(
        (window.place(), window.picked()),
        (Place::Window, vec![THIRD.to_string()])
    );

    // by Enter outside of it
    window.pick_search(Action::SearchPlaylist).await;
    window.look_for(search, "01").await;
    window.press(Named::Enter).await;
    assert_eq!(window.picked(), [FIRST]);

    // and by a second click on a found video, where the first moves the cursor
    window.pick_search(Action::SearchPlaylist).await;
    window.look_for(search, "").await;
    window.click_found(search, 1).await;
    assert_eq!(window.place(), Place::Search(search));
    window.click_found(search, 1).await;
    assert_eq!(
        (window.place(), window.picked()),
        (Place::Window, vec![PLAYING.to_string()])
    );

    assert_eq!(window.asked(), [], "going to a video asks for nothing");
}

#[tokio::test]
async fn the_search_of_the_playlist_has_one_video_to_go_to() {
    let search = Search::Playlist;
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchPlaylist).await;

    // the cursor moves as in the search of the library
    window.press(Named::ArrowDown).await;
    assert_eq!(window.found_in(search), [PLAYING]);
    window.press(Named::ArrowUp).await;
    window.press(Named::ArrowUp).await;
    assert_eq!(window.found_in(search), [NOT_IN_LIBRARY]);

    // and takes no second video with it, by a key or by a click
    window.press(Named::ArrowDown).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.found_in(search), [FIRST]);
    window.send(ShiftHeld(true)).await;
    window.click_found(search, 2).await;
    window.send(ShiftHeld(false)).await;
    assert_eq!(window.found_in(search), [THIRD]);

    // nothing found is nowhere to go
    window.look_for(search, "no video is called this").await;
    assert!(window.found_in(search).is_empty());
    assert_eq!(window.clicked(Action::GoToVideo.label()).len(), 0);
    window.press(Named::Enter).await;
    assert_eq!(window.place(), Place::Search(search));
    assert!(window.picked().is_empty());
}

#[tokio::test]
async fn an_open_search_of_the_playlist_looks_through_the_playlist_as_it_changes() {
    let search = Search::Playlist;
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchPlaylist).await;
    window.look_for(search, "lost").await;
    assert_eq!(window.found_in(search), [NOT_IN_LIBRARY]);

    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, PLAYING])));
    let told = window.told();
    window.send(told).await;
    assert!(window.found_in(search).is_empty(), "the video is gone");

    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([NOT_IN_LIBRARY, FIRST])));
    let told = window.told();
    window.send(told).await;
    assert_eq!(window.found_in(search), [NOT_IN_LIBRARY]);
}

#[tokio::test]
async fn a_search_scrolls_to_the_found_video_a_key_moved_to() {
    for search in [Search::Library, Search::Playlist, Search::Recent] {
        let mut window = Window::with_many(0).await;
        window.send(search.opens()).await;
        assert_eq!(window.scrolled(search.list()), 0.0);
        for found in 1..MANY {
            window.press(Named::ArrowDown).await;
            assert!(
                window.shows_reached(search.list()),
                "{search:?}, video {found}"
            );
        }
        let end = window.scrolled(search.list());
        assert!(end > 0.0, "{search:?} finds more than it shows");

        // from the last found video round to the first, and back
        window.press(Named::ArrowDown).await;
        assert_eq!(window.scrolled(search.list()), 0.0, "{search:?}");
        window.press(Named::ArrowUp).await;
        assert_eq!(window.scrolled(search.list()), end, "{search:?}");
    }
}

#[tokio::test]
async fn the_search_of_the_library_scrolls_to_a_found_video_taken_in() {
    let search = Search::Library;
    let mut window = Window::with_many(0).await;
    window.send(search.opens()).await;
    for taken_in in 1..MANY {
        window.press_with_shift(Named::ArrowDown).await;
        assert!(window.shows_reached(search.list()), "video {taken_in}");
    }
    assert_eq!(window.found().len(), MANY);
    assert!(window.scrolled(search.list()) > 0.0);
}

#[tokio::test]
async fn the_playlist_scrolls_to_the_found_video_it_goes_to() {
    let search = Search::Playlist;
    let far = numbered(MANY - 5);
    let mut window = Window::with_many(0).await;
    window.pick_search(Action::SearchPlaylist).await;
    window.look_for(search, &far).await;
    assert_eq!(window.found_in(search), [far.as_str()]);

    window.press(Named::Enter).await;
    assert_eq!(window.picked(), [far.as_str()]);
    assert!(window.shows_reached(PLAYLIST));
    assert!(window.scrolled(PLAYLIST) > 0.0);
}

// the recently added videos

#[tokio::test]
async fn the_recently_added_videos_are_those_of_the_time_span_newest_first() {
    let recent = Search::Recent;
    let mut window = Window::in_room().await;
    window.pick_search(Action::ShowRecentlyAdded).await;
    assert_eq!(window.place(), Place::Search(recent));
    assert!(window.shows(Action::AddToPlaylist.label()));

    // a month back, until another time span is picked
    assert_eq!(
        window.all_of(recent).await,
        [NOT_IN_PLAYLIST, THIRD, PLAYING]
    );
    window.send(TimespanChange(Timespan::Week)).await;
    assert_eq!(window.all_of(recent).await, [NOT_IN_PLAYLIST, THIRD]);
    assert!(window.shows("(2)"), "they are counted");
    window.send(TimespanChange(Timespan::Day)).await;
    assert_eq!(window.all_of(recent).await, [NOT_IN_PLAYLIST]);
    assert!(window.shows("(1)"));

    // the time span is kept while niketsu runs
    window.press(Named::Escape).await;
    assert_eq!(window.place(), Place::Window);
    window.pick_search(Action::ShowRecentlyAdded).await;
    assert_eq!(window.all_of(recent).await, [NOT_IN_PLAYLIST]);
    assert_eq!(window.asked(), [], "looking asks for nothing");
}

#[tokio::test]
async fn recently_added_videos_land_below_the_picked_one_or_at_the_end() {
    let recent = Search::Recent;
    let mut window = Window::in_room().await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, "Other.mkv"])));
    window.published();

    // several together, in their order, at the end with no video picked
    window.pick_search(Action::ShowRecentlyAdded).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.found_in(recent), [NOT_IN_PLAYLIST, THIRD]);
    window.click(Action::AddToPlaylist.label()).await;
    assert_eq!(
        window.asked_playlist(),
        [FIRST, "Other.mkv", NOT_IN_PLAYLIST, THIRD]
    );
    assert_eq!(
        window.place(),
        Place::Search(recent),
        "they stay for more to add"
    );

    // below the picked video, by Enter
    window.press(Named::Escape).await;
    window
        .core
        .shows(|ui| ui.playlist = Arc::new(Playlist::from_iter([FIRST, "Other.mkv"])));
    window.published();
    window.pick(FIRST).await;
    window.pick_search(Action::ShowRecentlyAdded).await;
    assert_eq!(window.found_in(recent), [NOT_IN_PLAYLIST], "as it was left");
    window.press(Named::ArrowDown).await;
    window.press(Named::Enter).await;
    assert_eq!(window.asked_playlist(), [FIRST, THIRD, "Other.mkv"]);
}

#[tokio::test]
async fn every_recently_added_video_is_shown_and_counted() {
    // more than the window shows at once
    const RECENT: usize = 150;
    let recent = Search::Recent;
    let mut window = Window::in_room().await;
    let files = (0..RECENT).map(|video| file(&numbered(video), HOUR));
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(files)));
    window.published();

    window.pick_search(Action::ShowRecentlyAdded).await;
    assert!(window.shows(&format!("({RECENT})")));
    window.click_found(recent, 0).await;
    window.send(ShiftHeld(true)).await;
    window.click_found(recent, RECENT - 1).await;
    assert_eq!(window.found_in(recent).len(), RECENT);
    let texts = window.texts();
    assert!(
        !texts.iter().any(|text| text.starts_with("Only")),
        "{texts:?}"
    );
}

#[tokio::test]
async fn the_search_of_the_library_follows_the_library_while_it_is_open() {
    let mut window = Window::in_room().await;
    window.pick_search(Action::SearchLibrary).await;
    window.look_for(Search::Library, "new").await;
    assert!(window.all_of(Search::Library).await.is_empty());

    // a scan finds the video while the search is open: as in the TUI
    let scanned = [file(FIRST, HOUR), file("New.mkv", HOUR)];
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(scanned)));
    let told = window.told();
    window.send(told).await;
    assert_eq!(window.all_of(Search::Library).await, ["New.mkv"]);
}

#[tokio::test]
async fn the_recently_added_videos_follow_the_library_while_they_are_shown() {
    let recent = Search::Recent;
    let mut window = Window::in_room().await;
    window.pick_search(Action::ShowRecentlyAdded).await;
    window.send(TimespanChange(Timespan::Day)).await;
    assert_eq!(window.all_of(recent).await, [NOT_IN_PLAYLIST]);

    let scanned = [file(FIRST, 2 * HOUR), file("New.mkv", HOUR / 2)];
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::from_iter(scanned)));
    let told = window.told();
    window.send(told).await;
    assert_eq!(window.all_of(recent).await, ["New.mkv", FIRST]);

    // and are those of the library as it is when they are opened
    window.press(Named::Escape).await;
    window
        .core
        .shows(|ui| ui.file_database = Arc::new(FileStore::default()));
    let told = window.told();
    window.send(told).await;
    window.pick_search(Action::ShowRecentlyAdded).await;
    assert!(window.all_of(recent).await.is_empty());
    assert_eq!(window.clicked(Action::AddToPlaylist.label()).len(), 0);
    window.press(Named::Enter).await;
    assert_eq!(window.asked(), []);
}

#[tokio::test]
async fn a_time_span_asked_for_elsewhere_opens_the_recently_added_videos() {
    let mut window = Window::in_room().await;
    window.send(Action::ChooseTimespan).await;
    assert_eq!(window.place(), Place::Search(Search::Recent));
    assert!(window.shows(Action::ShowRecentlyAdded.title()));

    // where the time spans are, the action is the list of them
    window.send(Action::ChooseTimespan).await;
    assert_eq!(window.place(), Place::Search(Search::Recent));
    assert_eq!(window.asked(), []);
}

// the saved playlists

#[tokio::test]
async fn a_saved_playlist_is_added_whole_below_the_picked_video() {
    let search = Search::Saved;
    let mut window = Window::with_saved().await;
    window.pick(FIRST).await;
    window.pick_search(Action::OpenSavedPlaylists).await;
    assert_eq!(window.place(), Place::Search(search));

    // the one under the cursor shows what it holds, and how much that is
    assert_eq!(window.found_in(search), [FIRST, PLAYING]);
    assert!(window.shows(&video_count(2)));
    assert!(!window.shows(SAVED_ONLY));
    window.press(Named::ArrowDown).await;
    assert_eq!(
        window.found_in(search),
        [THIRD, NOT_IN_PLAYLIST, SAVED_ONLY]
    );
    assert!(window.shows(&video_count(3)));
    assert!(window.shows(SAVED_ONLY));

    // a video the playlist holds stays where it is
    window.click(Action::AddToPlaylist.label()).await;
    assert_eq!(
        window.asked_playlist(),
        [
            FIRST,
            NOT_IN_PLAYLIST,
            SAVED_ONLY,
            PLAYING,
            THIRD,
            NOT_IN_LIBRARY
        ]
    );
    assert_eq!(
        window.place(),
        Place::Window,
        "the search has done its part"
    );
}

#[tokio::test]
async fn a_saved_playlist_is_added_by_enter_and_by_a_second_click() {
    let search = Search::Saved;
    let mut window = Window::with_saved().await;
    window.pick_search(Action::OpenSavedPlaylists).await;
    window.press(Named::ArrowUp).await;
    assert_eq!(window.found_in(search), [MATINEE], "the cursor goes round");
    window.press(Named::Enter).await;
    // nothing is picked: at the end
    assert_eq!(
        window.asked_playlist(),
        [FIRST, PLAYING, THIRD, NOT_IN_LIBRARY, MATINEE]
    );
    assert_eq!(window.place(), Place::Window);

    window.pick_search(Action::OpenSavedPlaylists).await;
    window.click_found(search, 1).await;
    assert_eq!(window.asked(), [], "the first click puts the cursor there");
    window.click_found(search, 1).await;
    assert_eq!(
        window.asked_playlist(),
        [
            FIRST,
            PLAYING,
            THIRD,
            NOT_IN_LIBRARY,
            MATINEE,
            NOT_IN_PLAYLIST,
            SAVED_ONLY
        ]
    );
    assert_eq!(window.place(), Place::Window);
}

#[tokio::test]
async fn one_saved_playlist_is_added_and_no_second_one_with_it() {
    let search = Search::Saved;
    let mut window = Window::with_saved().await;
    window.pick_search(Action::OpenSavedPlaylists).await;
    window.press_with_shift(Named::ArrowDown).await;
    assert_eq!(window.found_in(search), [FIRST, PLAYING]);
    window.send(ShiftHeld(true)).await;
    window.click_found(search, 2).await;
    window.send(ShiftHeld(false)).await;
    assert_eq!(window.found_in(search), [MATINEE]);
}

#[tokio::test]
async fn the_saved_playlists_are_searched_by_their_room_and_when_they_were_saved() {
    let search = Search::Saved;
    let mut window = Window::with_saved().await;
    window.pick_search(Action::OpenSavedPlaylists).await;
    window.look_for(search, "matinee").await;
    assert_eq!(window.found_in(search), [MATINEE]);
    window.look_for(search, "8 Nov").await;
    assert_eq!(
        window.found_in(search),
        [THIRD, NOT_IN_PLAYLIST, SAVED_ONLY]
    );

    // nothing found is nothing to add
    window.look_for(search, "no playlist is called this").await;
    assert!(window.found_in(search).is_empty());
    assert_eq!(window.clicked(Action::AddToPlaylist.label()).len(), 0);
    window.press(Named::Enter).await;
    assert_eq!(window.asked(), []);
    assert_eq!(window.place(), Place::Search(search));

    window.press(Named::Escape).await;
    assert_eq!(window.place(), Place::Window);
}

/// The saved playlists are read again as their list opens: one saved
/// while niketsu runs is there.
#[tokio::test]
async fn a_playlist_saved_meanwhile_is_there_when_the_list_opens_again() {
    let search = Search::Saved;
    let mut window = Window::in_room().await;
    window.pick_search(Action::OpenSavedPlaylists).await;
    assert!(window.found_in(search).is_empty(), "none is saved yet");
    window.press(Named::Escape).await;

    window.core.saved = saved_playlists();
    window.pick_search(Action::OpenSavedPlaylists).await;
    assert_eq!(window.found_in(search), [FIRST, PLAYING]);
}

// the help

#[tokio::test]
async fn the_help_lists_every_binding_in_the_words_of_core() {
    let mut window = Window::in_room().await;
    window.click(Action::OpenHelp.label()).await;
    assert_eq!(window.place(), Place::Help);

    // the parts of the window are tabs; the one picked shows its bindings
    for section in Section::ALL {
        window.send(HelpSection(*section)).await;
        let mut expected: Vec<String> =
            vec![Action::OpenHelp.title().into(), Action::Back.label().into()];
        expected.extend(Section::ALL.iter().map(|tab| tab.title().to_string()));
        expected.push(section.title().into());
        for binding in section.bindings() {
            expected.push(binding.action.label().into());
            expected.push(binding.action.description().into());
            // nothing, for an action that its control alone triggers
            let inputs: Vec<String> = binding.inputs.iter().map(|input| input.name()).collect();
            expected.push(inputs.join(", "));
        }

        // the modal lies on the window: its texts are the last ones
        let texts = window.texts();
        let modal = &texts[texts.len() - expected.len()..];
        assert_eq!(modal, expected);
    }
}

#[tokio::test]
async fn the_help_says_the_keys_that_no_control_says() {
    let mut window = Window::in_room().await;
    window.click(Action::OpenHelp.label()).await;
    let mut shown = Vec::new();
    for section in Section::ALL {
        window.send(HelpSection(*section)).await;
        shown.extend(window.texts());
    }
    // what a row of a list is clicked or dragged for, and the keys
    for said in [
        "Double click",
        "Shift+Down, Shift+Click",
        "Drag",
        "Del",
        "Enter, Double click",
        "Space, Ctrl+Space",
        "Esc",
        "F1",
    ] {
        assert!(shown.iter().any(|text| text == said), "{said:?}");
    }
}

/// What is typed into the filter shows the bindings of every part that
/// fit it, each under the title of its part, and nothing else.
#[tokio::test]
async fn the_filter_of_the_help_shows_what_fits_of_every_part() {
    let mut window = Window::in_room().await;
    window.click(Action::OpenHelp.label()).await;
    window.type_into(help::FILTER, "drag").await;
    let shown = help_texts(&window);
    let shows = |text: &str| shown.iter().any(|shown| shown == text);
    assert!(shows(Action::Move.label()));
    assert!(!shows(Action::RescanLibrary.label()));
    // the title of the part, beside its tab
    let playlist = Section::Playlist.title();
    assert_eq!(shown.iter().filter(|text| *text == playlist).count(), 2);

    // nothing fits: the help says so
    window.type_into(help::FILTER, "qqq").await;
    assert!(help_texts(&window).contains(&nothing_listed(Listed::Found).0.to_string()));

    // a tab shows its part whole, and the help opens with nothing typed
    window.send(HelpSection(Section::Library)).await;
    assert!(help_texts(&window).contains(&Action::RescanLibrary.label().to_string()));
    window.type_into(help::FILTER, "qqq").await;
    window.press(Named::Escape).await;
    window.click(Action::OpenHelp.label()).await;
    assert!(help_texts(&window).contains(&Action::RescanLibrary.label().to_string()));
}

/// The texts of the help, which lies on the window: from its title and its
/// button on.
fn help_texts(window: &Window) -> Vec<String> {
    let texts = window.texts();
    let start = texts
        .windows(2)
        .position(|two| two[0] == Action::OpenHelp.title() && two[1] == Action::Back.label())
        .expect("the help is open");
    texts[start..].to_vec()
}

/// Every button of the window has a key, held with Ctrl or a function
/// key, which reaches the window while a field has the keyboard as well.
#[tokio::test]
async fn the_buttons_of_the_window_have_keys() {
    let mut window = Window::in_room().await;
    let opens = [
        (Key::CTRL_P, Place::Settings),
        (Key::F1, Place::Help),
        (Key::CTRL_F, Place::Search(Search::Library)),
        (Key::CTRL_SHIFT_F, Place::Search(Search::Playlist)),
        (Key::CTRL_R, Place::Search(Search::Recent)),
        (Key::CTRL_O, Place::Search(Search::Saved)),
    ];
    for (key, place) in opens {
        window
            .send(KeyPress {
                key,
                captured: false,
            })
            .await;
        assert_eq!(window.place(), place, "{key:?}");
        window.press(Named::Escape).await;
    }

    window
        .send(KeyPress {
            key: Key::CTRL_SPACE,
            captured: false,
        })
        .await;
    assert_eq!(window.asked(), [ReadyToggle.into()]);
    window
        .send(KeyPress {
            key: Key::F5,
            captured: false,
        })
        .await;
    assert_eq!(window.asked(), [FileDatabaseChange::StartUpdate.into()]);
    // sharing is started and stopped by the same key
    window
        .send(KeyPress {
            key: Key::CTRL_SHIFT_S,
            captured: false,
        })
        .await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);
    window.core.shows(|ui| ui.video_share = true);
    window.published();
    window
        .send(KeyPress {
            key: Key::CTRL_SHIFT_S,
            captured: false,
        })
        .await;
    assert_eq!(window.asked(), [FileShareChange {}.into()]);
}

#[tokio::test]
async fn the_help_is_left_by_its_button_and_by_esc() {
    let mut window = Window::in_room().await;
    window.click(Action::OpenHelp.label()).await;
    assert_eq!(window.place(), Place::Help);
    window.press(Named::Escape).await;
    assert_eq!(window.place(), Place::Window);

    window.click(Action::OpenHelp.label()).await;
    // the button of the help is the last one that says so
    let back = window.clicked(Action::Back.label());
    for message in back {
        window.send(message).await;
    }
    assert_eq!(window.place(), Place::Window);
    assert_eq!(window.asked(), [], "reading the help asks for nothing");
}

// every action

#[tokio::test]
async fn the_window_offers_every_action_of_the_core_set() {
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

    // a gap would be a "no" in the table of `client/ui/DESIGN.md` §3
    assert_eq!(of(Scope::CoreSet), []);

    // none of the TUI's extras is offered, and they need not be
    let extras = Action::ALL
        .iter()
        .filter(|action| action.scope() == Scope::Ratatui);
    assert_eq!(of(Scope::Ratatui), extras.copied().collect::<Vec<_>>());

    // of the ways to move around the window has those of its lists, the
    // way back, and filling in a folder
    let moved_by = [
        Action::MoveUp,
        Action::MoveDown,
        Action::Back,
        Action::Complete,
    ];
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
    let extras = Action::ALL
        .iter()
        .filter(|action| action.scope() == Scope::Ratatui);
    for action in extras {
        window.send(*action).await;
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
        Action::BrowseFolders,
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

// the history of the playlist

#[tokio::test]
async fn undo_and_redo_are_offered_as_core_says_and_ask_core() {
    let mut window = Window::in_room().await;
    let undo = Action::UndoPlaylistChange.label();
    let redo = Action::RedoPlaylistChange.label();
    assert_eq!(window.clicked(undo).len(), 0, "nothing to undo");
    assert_eq!(window.clicked(redo).len(), 0, "nothing to redo");

    let undo_only = HistorySteps {
        undo: true,
        redo: false,
    };
    window.core.shows(|ui| ui.playlist_steps = undo_only);
    window.published();
    window.click(undo).await;
    assert_eq!(window.asked(), [PlaylistStep::Undo.into()]);
    assert_eq!(window.clicked(redo).len(), 0);

    let redo_only = HistorySteps {
        undo: false,
        redo: true,
    };
    window.core.shows(|ui| ui.playlist_steps = redo_only);
    window.published();
    window.click(redo).await;
    assert_eq!(window.asked(), [PlaylistStep::Redo.into()]);
}

#[tokio::test]
async fn ctrl_z_undoes_only_while_no_field_has_the_keyboard() {
    let mut window = Window::in_room().await;
    let captured = false;
    window
        .send(KeyPress {
            key: Key::UNDO,
            captured,
        })
        .await;
    window
        .send(KeyPress {
            key: Key::REDO,
            captured,
        })
        .await;
    assert_eq!(
        window.asked(),
        [PlaylistStep::Undo.into(), PlaylistStep::Redo.into()]
    );

    // the field of the chat lets Ctrl+Z through, and it is still not the
    // playlist's
    window.focus(chat::MESSAGE).await;
    window
        .send(KeyPress {
            key: Key::UNDO,
            captured,
        })
        .await;
    assert_eq!(window.asked(), []);
}
