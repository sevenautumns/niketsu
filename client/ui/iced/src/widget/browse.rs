//! Browsing for a library folder, in the window: "Browse" beside "Add
//! folder" opens the system's dialog for a folder, and the folder picked
//! there is added as a typed one is (`client/ui/DESIGN.md` §7).

use std::path::PathBuf;

use futures::future::BoxFuture;
use iced::Task;
use niketsu_core::ui::{Action, folder_to_add};

use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

/// Asks the user for a folder: [`system`], but in a test, which says its
/// own and opens no dialog.
pub type FolderPicker = fn() -> BoxFuture<'static, Option<PathBuf>>;

/// The system's dialog for a folder, titled as the button that adds one.
/// It answers nothing when it was closed without a pick, and when it could
/// not be opened: the two are not told apart.
pub fn system() -> BoxFuture<'static, Option<PathBuf>> {
    let dialog = rfd::AsyncFileDialog::new().set_title(Action::AddLibraryFolder.label());
    Box::pin(async move {
        let picked = dialog.pick_folder().await;
        picked.map(|folder| folder.path().to_path_buf())
    })
}

/// Opens the dialog, unless one is open: the settings note that one is.
pub fn open(model: &mut ViewModel) -> Task<Message> {
    if model.settings_widget_state.picking() {
        return Task::none();
    }
    model.settings_widget_state.set_picking(true);
    Task::perform((model.pick_folder)(), |picked| FolderPicked(picked).into())
}

/// The dialog was closed, with the folder picked or with none.
#[derive(Debug, Clone)]
pub struct FolderPicked(pub Option<PathBuf>);

impl MessageHandler for FolderPicked {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.settings_widget_state.set_picking(false);
        let folders = model.settings_widget_state.folders();
        let picked = self.0.map(|folder| folder.to_string_lossy().into_owned());
        if let Some(folder) = picked.and_then(|picked| folder_to_add(&picked, folders)) {
            let mut folders = folders.to_vec();
            folders.push(folder);
            model.change_folders(folders);
        }
        Task::none()
    }
}
