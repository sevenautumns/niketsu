//! What the settings are told that an [`Action`](niketsu_core::ui::Action)
//! cannot say: what is typed into the join form, as the relay, its port
//! or a folder, which folder goes, which theme is picked.

use iced::{Task, Theme};

use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

#[derive(Debug, Clone)]
pub struct UsernameInput(pub String);

impl MessageHandler for UsernameInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.join.username = self.0;
        Task::none()
    }
}

#[derive(Debug, Clone)]
pub struct RoomInput(pub String);

impl MessageHandler for RoomInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.join.room = self.0;
        Task::none()
    }
}

#[derive(Debug, Clone)]
pub struct PasswordInput(pub String);

impl MessageHandler for PasswordInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.join.password = self.0;
        Task::none()
    }
}

/// The relay is being typed. It is taken over by
/// [`Action::SetRelay`](niketsu_core::ui::Action::SetRelay), which Enter in
/// its field sends.
#[derive(Debug, Clone)]
pub struct RelayInput(pub String);

impl MessageHandler for RelayInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.reached.relay = self.0;
        Task::none()
    }
}

/// The port of the relay is being typed. It is taken over by
/// [`Action::SetPort`](niketsu_core::ui::Action::SetPort).
#[derive(Debug, Clone)]
pub struct PortInput(pub String);

impl MessageHandler for PortInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.reached.port = self.0;
        Task::none()
    }
}

/// A library folder is being typed. It is added by
/// [`Action::AddLibraryFolder`](niketsu_core::ui::Action::AddLibraryFolder).
#[derive(Debug, Clone)]
pub struct FolderInput(pub String);

impl MessageHandler for FolderInput {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.folder = self.0;
        Task::none()
    }
}

/// The library folder at this place of the list is removed.
#[derive(Debug, Clone)]
pub struct RemoveFolder(pub usize);

impl MessageHandler for RemoveFolder {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let mut folders = model.settings_widget_state.folders().to_vec();
        if self.0 < folders.len() {
            folders.remove(self.0);
            model.change_folders(folders);
        }
        Task::none()
    }
}

/// A theme was picked. It is the window's own, and written down at once.
#[derive(Debug, Clone)]
pub struct ThemeChange(pub Theme);

impl MessageHandler for ThemeChange {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.iced_config.theme = self.0;
        model.save_own();
        Task::none()
    }
}
