use iced::widget::text::{Rich, Span};
use iced::widget::{
    Column, Container, Id, Row, Scrollable, TextInput, column, pick_list, row, space, text,
    text_input, toggler,
};
use iced::{Alignment, Element, Length, Theme};
use niketsu_core::config::Config;
use niketsu_core::ui::{
    Action, FittingFolder, TextField, cut_off_note, folder_to_add, port_note, typed_port,
};

use self::message::{
    FolderInput, PasswordInput, PickFolder, PortInput, RelayInput, RemoveFolder, RoomInput,
    ThemeChange, UsernameInput,
};
use crate::message::Message;
use crate::perform::Place;
use crate::styling::{self, space as gap, text_size, width};
use crate::widget::control::{control, row as row_button};

pub mod message;

/// The ids of the fields that are typed into.
pub const USERNAME: &str = "join_username";
pub const ROOM: &str = "join_room";
pub const PASSWORD: &str = "join_password";
pub const RELAY: &str = "settings_relay";
pub const PORT: &str = "settings_port";
pub const FOLDER: &str = "library_folder";

/// At the top of the window: its hover shows below it.
pub fn open_button() -> Element<'static, Message> {
    control(Action::OpenSettings, Place::Window).below().into()
}

/// A row of a form: what the control is, as text, and the control.
fn field<'a>(label: &'a str, control: impl Into<Element<'a, Message>>) -> Row<'a, Message> {
    row![text(label).width(width::LABEL), control.into()]
        .spacing(gap::M)
        .align_y(Alignment::Center)
}

/// A field that is typed into. Enter in it is `entered`: what was typed
/// takes effect then, and not before.
fn typed_field<'a>(
    field: TextField,
    id: &'static str,
    typed: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    entered: Action,
) -> TextInput<'a, Message> {
    text_input(field.placeholder(), typed)
        .id(Id::new(id))
        .on_input(on_input)
        .on_submit(entered.into())
}

/// A field of the join form. Enter in any of them joins the room.
fn join_field<'a>(
    field: TextField,
    id: &'static str,
    typed: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> TextInput<'a, Message> {
    typed_field(field, id, typed, on_input, Action::JoinRoom)
}

/// The settings: the form a room is joined with and its one main button,
/// then what niketsu keeps, and the library folders. A switch and the theme
/// take effect as they change, the relay and the port with Enter. Nothing
/// here is saved by the user: a change is asked of core, which applies and
/// keeps it.
pub fn view<'a>(state: &'a SettingsWidgetState, theme: &Theme) -> Element<'a, Message> {
    let title = row![
        text(Action::OpenSettings.label())
            .size(text_size::TITLE)
            .width(Length::Fill),
        control(Action::RestoreDefaults, Place::Settings),
        control(Action::Back, Place::Settings),
    ]
    .spacing(gap::S)
    .align_y(Alignment::Center);

    let join = column![
        field(
            TextField::Username.label(),
            join_field(
                TextField::Username,
                USERNAME,
                &state.join.username,
                |name| { UsernameInput(name).into() }
            ),
        ),
        field(
            TextField::Room.label(),
            join_field(TextField::Room, ROOM, &state.join.room, |room| {
                RoomInput(room).into()
            }),
        ),
        field(
            TextField::Password.label(),
            join_field(
                TextField::Password,
                PASSWORD,
                &state.join.password,
                |password| { PasswordInput(password).into() }
            )
            .secure(true),
        ),
        row![
            space().width(Length::Fill),
            control(Action::JoinRoom, Place::Settings).style(styling::primary),
        ],
    ]
    .spacing(gap::M);

    // while the port is not a port, Enter and Confirm take nothing over:
    // core says why, below the field
    let typed_port = typed_field(
        TextField::Port,
        PORT,
        &state.reached.port,
        |port| PortInput(port).into(),
        Action::SetPort,
    );
    let confirm = control(Action::Confirm, Place::Settings).enabled(state.waits());
    let mut port = column![field(
        TextField::Port.label(),
        row![typed_port, confirm]
            .spacing(gap::S)
            .align_y(Alignment::Center),
    )]
    .spacing(gap::XS);
    if let Some((note, tone)) = port_note(&state.reached.port) {
        let note = text(note).style(styling::modal_tone(tone));
        port = port.push(row![space().width(width::LABEL), note].spacing(gap::M));
    }

    let kept = column![
        field(
            TextField::Relay.label(),
            typed_field(
                TextField::Relay,
                RELAY,
                &state.reached.relay,
                |relay| RelayInput(relay).into(),
                Action::SetRelay,
            ),
        ),
        port,
        field(
            Action::SetJoinOnStart.label(),
            toggler(state.config.auto_connect).on_toggle(|_| Action::SetJoinOnStart.into()),
        ),
        field(
            Action::SetKeepSharing.label(),
            toggler(state.config.auto_share).on_toggle(|_| Action::SetKeepSharing.into()),
        ),
        field(
            Action::ChooseTheme.label(),
            pick_list(styling::themes(), Some(theme.clone()), |theme| {
                ThemeChange(theme).into()
            }),
        ),
    ]
    .spacing(gap::M);

    let folders = state.folders().iter().enumerate().map(|(place, folder)| {
        row![
            text(folder.as_str()).width(Length::Fill),
            control(Action::RemoveLibraryFolder, Place::Settings)
                .style(styling::destructive)
                .sends(RemoveFolder(place)),
        ]
        .spacing(gap::S)
        .align_y(Alignment::Center)
        .into()
    });
    let library = column![
        text(Action::OpenLibraryFolders.title()).size(text_size::HEADING),
        Column::with_children(folders).spacing(gap::S),
        column![
            row![
                text_input(TextField::LibraryFolder.placeholder(), &state.folder)
                    .id(Id::new(FOLDER))
                    .on_input(|folder| FolderInput(folder).into())
                    .on_submit(Action::AddLibraryFolder.into()),
                control(Action::AddLibraryFolder, Place::Settings),
                control(Action::BrowseFolders, Place::Settings).enabled(!state.picking),
            ]
            .spacing(gap::S),
            fitting(state),
        ]
        .spacing(gap::XS),
    ]
    .spacing(gap::M);

    let form = column![title, join, kept, library]
        .width(Length::Fill)
        .spacing(gap::L)
        .padding(gap::M);

    Container::new(Scrollable::new(form))
        .style(styling::modal)
        .padding(gap::M)
        .max_width(width::FORM)
        .center_y(Length::Shrink)
        .into()
}

/// The folders the path typed into the field of the folders may go on
/// to, below it, what fits the typed underlined: the one filled in last is
/// picked, and a click fills one in. Nothing while none fits.
fn fitting(state: &SettingsWidgetState) -> Column<'_, Message> {
    let mut listed = Column::new().spacing(gap::XS);
    if let Some((note, tone)) = cut_off_note(state.fitting.len()) {
        listed = listed.push(text(note).style(styling::modal_tone(tone)));
    }
    let rows = state.fitting.iter().enumerate().map(|(index, found)| {
        let picked = state.stepped == Some(index);
        row_button(Rich::with_spans(path(found)).width(Length::Fill))
            .padding(gap::XS)
            .width(Length::Fill)
            .on_press(PickFolder(index).into())
            .style(styling::list_row(picked))
            .into()
    });
    listed.extend(rows)
}

/// The path of a folder that fits, with what fits the typed underlined.
fn path(found: &FittingFolder) -> Vec<Span<'_, Message>> {
    let mut spans: Vec<Span<'_, Message>> = Vec::new();
    let mut run = String::new();
    let mut underlined = false;
    for (index, char) in found.path.chars().enumerate() {
        let hit = found.hits.contains(&index);
        if hit != underlined && !run.is_empty() {
            spans.push(Span::new(std::mem::take(&mut run)).underline(underlined));
        }
        underlined = hit;
        run.push(char);
    }
    if !run.is_empty() {
        spans.push(Span::new(run).underline(underlined));
    }
    spans
}

/// What is typed into the join form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JoinForm {
    pub username: String,
    pub room: String,
    pub password: String,
}

impl JoinForm {
    /// The form as `config` fills it.
    fn of(config: &Config) -> Self {
        Self {
            username: config.username.to_string(),
            room: config.room.to_string(),
            password: config.password.clone(),
        }
    }
}

/// What is typed as the relay and its port: where rooms are reached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReachedAt {
    pub relay: String,
    pub port: String,
}

impl ReachedAt {
    /// The two fields as `config` fills them.
    fn of(config: &Config) -> Self {
        Self {
            relay: config.relay.clone(),
            port: config.port.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsWidgetState {
    /// The config as core has it. The switches and the folders show it,
    /// and only core changes it: a change asked for is shown ahead of
    /// core's answer, which is the config again.
    config: Config,
    join: JoinForm,
    reached: ReachedAt,
    /// A library folder being typed.
    folder: String,
    /// The folders it may go on to.
    fitting: Vec<FittingFolder>,
    /// The one of them filled in last.
    stepped: Option<usize>,
    /// Whether the system's dialog for a folder is open.
    picking: bool,
    active: bool,
}

impl SettingsWidgetState {
    pub fn new(config: &Config) -> Self {
        Self {
            join: JoinForm::of(config),
            reached: ReachedAt::of(config),
            config: config.clone(),
            folder: String::new(),
            fitting: Vec::new(),
            stepped: None,
            picking: false,
            active: false,
        }
    }

    /// Opens the settings as `config` has them: what was typed before and
    /// not committed is gone. A dialog for a folder stays open.
    pub fn open(&mut self, config: &Config) {
        *self = Self {
            picking: self.picking,
            ..Self::new(config)
        };
        self.active = true;
    }

    /// Whether the system's dialog for a folder is open.
    pub fn picking(&self) -> bool {
        self.picking
    }

    /// Notes that the dialog for a folder was opened, or closed.
    pub fn set_picking(&mut self, picking: bool) {
        self.picking = picking;
    }

    pub fn close(&mut self) {
        self.active = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Takes over a config that changed while the settings may be open. A
    /// field that is typed into keeps what was typed into it.
    pub fn follow(&mut self, config: &Config) {
        let (before, now) = (JoinForm::of(&self.config), JoinForm::of(config));
        if self.join.username == before.username {
            self.join.username = now.username;
        }
        if self.join.room == before.room {
            self.join.room = now.room;
        }
        if self.join.password == before.password {
            self.join.password = now.password;
        }
        let (before, now) = (ReachedAt::of(&self.config), ReachedAt::of(config));
        if self.reached.relay == before.relay {
            self.reached.relay = now.relay;
        }
        if self.reached.port == before.port {
            self.reached.port = now.port;
        }
        self.config = config.clone();
    }

    /// The settings core keeps, as the form shows them.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The username, the room and its password, as typed.
    pub fn join(&self) -> (String, String, String) {
        let JoinForm {
            username,
            room,
            password,
        } = self.join.clone();
        (username, room, password)
    }

    /// The library folders.
    pub fn folders(&self) -> &[String] {
        &self.config.media_dirs
    }

    /// Shows `folders` as the library folders, ahead of core's answer.
    pub fn show_folders(&mut self, folders: Vec<String>) {
        self.config.media_dirs = folders;
    }

    /// `folder` is typed as a library folder: what was listed for what
    /// was typed before is gone.
    pub fn type_folder(&mut self, folder: String) {
        self.folder = folder;
        self.fitting.clear();
        self.stepped = None;
    }

    /// Lists `found` below the field, the folders the path `typed` may go
    /// on to, if the field still holds it.
    pub fn list_fitting(&mut self, typed: &str, found: Vec<FittingFolder>) {
        if self.folder == typed {
            self.fitting = found;
            self.stepped = None;
        }
    }

    /// The folders listed below the field.
    #[cfg(test)]
    pub fn fitting(&self) -> &[FittingFolder] {
        &self.fitting
    }

    /// The folder in the field.
    #[cfg(test)]
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Fills in the next of the folders that fit, from the last on to the
    /// first. They stay listed until something is typed.
    pub fn fill_in_next(&mut self) {
        let count = self.fitting.len();
        if count > 0 {
            let next = self.stepped.map_or(0, |at| (at + 1) % count);
            self.fill_in(next);
        }
    }

    /// Fills in the folder at `index` of those that fit.
    pub fn fill_in(&mut self, index: usize) {
        if let Some(found) = self.fitting.get(index) {
            self.folder = found.path.clone();
            self.stepped = Some(index);
        }
    }

    /// The folder to add for what was typed, as core decides it
    /// ([`folder_to_add`]), if any. The field is left empty either way.
    pub fn take_folder(&mut self) -> Option<String> {
        self.fitting.clear();
        self.stepped = None;
        let typed = std::mem::take(&mut self.folder);
        folder_to_add(&typed, &self.config.media_dirs)
    }

    /// Turns "Join on start" around.
    pub fn toggle_join_on_start(&mut self) {
        self.config.auto_connect = !self.config.auto_connect;
    }

    /// Turns "Keep sharing" around.
    pub fn toggle_keep_sharing(&mut self) {
        self.config.auto_share = !self.config.auto_share;
    }

    /// Takes over the relay and the port as typed, and says whether that
    /// changed either. Nothing is taken over while the port is not a port.
    pub fn take_over_reached(&mut self) -> bool {
        let Some(port) = typed_port(&self.reached.port) else {
            return false;
        };
        let changed = self.differs(port);
        self.config.relay = self.reached.relay.clone();
        self.config.port = port;
        changed
    }

    /// Whether a relay or a port that was typed waits to be taken over:
    /// the port is a port, and one of the two is not what is kept.
    pub fn waits(&self) -> bool {
        typed_port(&self.reached.port).is_some_and(|port| self.differs(port))
    }

    /// Whether the relay typed, or `port`, is not what is kept.
    fn differs(&self, port: u16) -> bool {
        self.reached.relay != self.config.relay || port != self.config.port
    }

    /// Drops what was typed as the relay and the port and not taken over.
    pub fn drop_reached(&mut self) {
        self.reached = ReachedAt::of(&self.config);
    }
}
