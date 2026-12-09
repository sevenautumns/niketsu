use iced::widget::{
    Button, Column, Container, Row, Scrollable, button, checkbox, column, pick_list, row, text,
    text_input,
};
use iced::{Alignment, Element, Length, Theme};
use message::ThemeChange;
use niketsu_core::config::Config;
use niketsu_core::ui::{Action, TextField};

use self::message::{
    Abort, Activate, AddPath, ApplyClose, ApplyCloseSave, AutoConnectCheckbox, ConnectApplyClose,
    ConnectApplyCloseSave, DeletePath, PasswordInput, PathInput, Reset, RoomInput,
    SettingsWidgetMessage, UsernameInput,
};
use crate::config::IcedConfig;
use crate::message::Message;
use crate::styling::{self, space as gap, text_size, width};

pub mod message;

pub fn open_button() -> Element<'static, Message> {
    Button::new(Action::OpenSettings.label())
        .on_press(SettingsWidgetMessage::from(Activate).into())
        .style(styling::plain)
        .into()
}

/// A row of a form: what the control is, as text, and the control.
fn field<'a>(
    label: &'a str,
    control: impl Into<Element<'a, SettingsWidgetMessage>>,
) -> Row<'a, SettingsWidgetMessage> {
    row![text(label).width(width::LABEL), control.into()]
        .spacing(gap::M)
        .align_y(Alignment::Center)
}

/// A button as wide as its share of the row, its words in the middle.
fn wide<'a>(label: &'a str) -> Button<'a, SettingsWidgetMessage> {
    button(text(label).width(Length::Fill).center()).width(Length::Fill)
}

// The buttons that apply, connect and save, and the words on them, go with
// session 8 of `client/ui/PLAN.md`, which puts this form on implicit saving.
pub fn view(state: &SettingsWidgetState) -> Element<'_, Message> {
    let folders: Vec<_> = state
        .config
        .media_dirs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            row![
                text_input(TextField::LibraryFolder.placeholder(), d)
                    .on_input(move |p| PathInput(i, p).into()),
                button(Action::RemoveLibraryFolder.label())
                    .style(styling::destructive)
                    .on_press(DeletePath(i).into()),
            ]
            .spacing(gap::S)
            .into()
        })
        .collect();

    let title = row![
        text(Action::OpenSettings.label())
            .size(text_size::TITLE)
            .width(Length::Fill),
        button("Reset").style(styling::plain).on_press(Reset.into()),
        button(Action::Back.label())
            .style(styling::plain)
            .on_press(Abort.into()),
    ]
    .spacing(gap::S)
    .align_y(Alignment::Center);

    let general = column![
        text("General").size(text_size::HEADING),
        field(
            TextField::Room.label(),
            text_input(TextField::Room.placeholder(), &state.config.room)
                .on_input(|u| RoomInput(u.into()).into()),
        ),
        field(
            TextField::Password.label(),
            text_input(TextField::Password.placeholder(), &state.config.password)
                .on_input(|u| PasswordInput(u).into())
                .secure(true),
        ),
        field(
            TextField::Username.label(),
            text_input(TextField::Username.placeholder(), &state.config.username)
                .on_input(|u| UsernameInput(u.into()).into()),
        ),
        field(
            Action::SetJoinOnStart.label(),
            checkbox(state.config.auto_connect).on_toggle(|b| AutoConnectCheckbox(b).into()),
        ),
        field(
            Action::ChooseTheme.label(),
            pick_list(Theme::ALL, Some(state.iced_config.theme.clone()), |theme| {
                ThemeChange(theme).into()
            }),
        ),
    ]
    .spacing(gap::M);

    let library = column![
        text(Action::OpenLibraryFolders.label()).size(text_size::HEADING),
        Column::with_children(folders).spacing(gap::S),
        button(Action::AddLibraryFolder.label())
            .style(styling::plain)
            .on_press(AddPath.into()),
    ]
    .spacing(gap::M);

    let confirm = column![
        row![
            wide("Apply")
                .style(styling::plain)
                .on_press(ApplyClose.into()),
            wide("Connect")
                .style(styling::primary)
                .on_press(ConnectApplyClose.into()),
        ]
        .spacing(gap::S),
        row![
            wide("Apply & Save")
                .style(styling::plain)
                .on_press(ApplyCloseSave.into()),
            wide("Connect & Save")
                .style(styling::plain)
                .on_press(ConnectApplyCloseSave.into()),
        ]
        .spacing(gap::S),
    ]
    .spacing(gap::S);

    let form = column![title, general, library, confirm]
        .width(Length::Fill)
        .spacing(gap::L)
        .padding(gap::M);

    let base: Element<'_, SettingsWidgetMessage> = Container::new(Scrollable::new(form))
        .style(styling::modal)
        .padding(gap::M)
        .max_width(width::FORM)
        .center_y(Length::Shrink)
        .into();
    base.map(Message::from)
}

#[derive(Debug, Clone)]
pub struct SettingsWidgetState {
    iced_config: IcedConfig,
    config: Config,
    active: bool,
}

impl SettingsWidgetState {
    pub fn new(config: Config, iced_config: IcedConfig) -> Self {
        Self {
            iced_config,
            config,
            active: false,
        }
    }

    pub fn activate(&mut self) {
        self.active = true;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn iced_config(&self) -> &IcedConfig {
        &self.iced_config
    }

    pub fn set_pane_ratio(&mut self, ratio: f32) {
        self.iced_config.pane_ratio = ratio;
    }
}
