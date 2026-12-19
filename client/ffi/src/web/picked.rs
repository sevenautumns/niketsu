//! The library of a page: the folders its user picked there. The page hands
//! over a folder's name and its files, which the `<video>` plays from `blob:`
//! addresses; they are gone with the page.

use std::collections::BTreeMap;
use std::future::{pending, ready};
use std::path::Path;
use std::time::SystemTime;

use async_trait::async_trait;
use niketsu::file_database::{
    FileDatabaseEvent, FileDatabaseTrait, FileEntry, FileStore, Location, OpeningFile,
    UpdateComplete,
};
use niketsu::playlist::Video;
use tokio::sync::mpsc::UnboundedReceiver;

/// A file of a picked folder.
pub(crate) struct Picked {
    pub(crate) name: String,
    /// What the `<video>` plays it from.
    pub(crate) address: String,
    pub(crate) changed: SystemTime,
}

/// What the user did to the folders, in the order they did it.
pub(crate) enum FolderChange {
    /// A folder of the same name is replaced.
    Added {
        folder: String,
        files: Vec<Picked>,
    },
    Removed {
        folder: String,
    },
}

#[derive(Debug)]
pub(crate) struct Library {
    /// The videos of each folder.
    folders: BTreeMap<String, Vec<FileEntry>>,
    found: FileStore,
    changes: UnboundedReceiver<FolderChange>,
    /// Whether core has heard that there is nothing to look through.
    told: bool,
}

impl Library {
    pub(crate) fn new(changes: UnboundedReceiver<FolderChange>) -> Self {
        Self {
            folders: BTreeMap::new(),
            found: FileStore::default(),
            changes,
            told: false,
        }
    }

    /// The browser no longer keeps the files of `folder` for the page.
    fn let_go(&mut self, folder: &str) {
        for video in self.folders.remove(folder).into_iter().flatten() {
            if let Location::Uri(address) = video.location() {
                give_back(address);
            }
        }
    }

    fn change(&mut self, change: FolderChange) {
        match change {
            FolderChange::Added { folder, files } => {
                self.let_go(&folder);
                let videos = files.into_iter().filter_map(|file| {
                    if Video::of_file(Path::new(&file.name)).is_none() {
                        give_back(&file.address);
                        return None;
                    }
                    let address = Location::Uri(file.address.into());
                    Some(FileEntry::new(file.name, address, Some(file.changed)))
                });
                self.folders.insert(folder, videos.collect());
            }
            FolderChange::Removed { folder } => self.let_go(&folder),
        }
        self.found = self.folders.values().flatten().cloned().collect();
    }
}

/// The browser need no longer keep the file at `address` for the page.
fn give_back(address: &str) {
    // an address it does not know is none of its concern
    let _ = web_sys::Url::revoke_object_url(address);
}

#[async_trait]
impl FileDatabaseTrait for Library {
    /// The folders change by what the page hands over, in its order.
    fn change_folders(&mut self, _: Vec<String>) {}

    /// What is picked is all there is: there is nothing to look through.
    fn start_update(&mut self) {}

    fn stop_update(&mut self) {}

    fn find_file(&self, name: &str) -> Option<FileEntry> {
        self.found.find_file(name)
    }

    fn all_files(&self) -> &FileStore {
        &self.found
    }

    /// A page shares nothing: it is not offered.
    fn open(&self, _: &FileEntry) -> OpeningFile {
        Box::pin(ready(Err(std::io::ErrorKind::Unsupported.into())))
    }

    async fn event(&mut self) -> Option<FileDatabaseEvent> {
        // core takes a library for one that is being scanned until it hears
        // otherwise, which a page without a folder would never say
        if !std::mem::replace(&mut self.told, true) {
            return Some(UpdateComplete { scanned: false }.into());
        }
        let Some(change) = self.changes.recv().await else {
            return pending().await;
        };
        self.change(change);
        Some(UpdateComplete { scanned: false }.into())
    }
}
