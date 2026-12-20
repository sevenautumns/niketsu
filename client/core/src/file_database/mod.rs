use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use arcstr::ArcStr;
use async_trait::async_trait;
use enum_dispatch::enum_dispatch;
use futures::future::BoxFuture;
use im::Vector;
use itertools::Itertools;
use rayon::prelude::IntoParallelRefIterator;
use tokio::io::{AsyncRead, AsyncSeek};
use tracing::trace;

use super::ui::{MessageLevel, MessageSource, PlayerMessage, set};
use super::{CoreModel, EventHandler};
use crate::fuzzy::{FuzzyEntry, FuzzySearch, FuzzySearchable};

#[cfg(feature = "files")]
mod folders;

#[cfg(feature = "files")]
pub use folders::{FileDatabase, open_path};

/// What the name of a file mpv plays ends in: `--video-exts`, then
/// `--audio-exts` of mpv 0.42 (`mpv --list-options`), and from `mts` on
/// what it plays and leaves out of them. mpv itself looks into a file, not
/// at its name.
const PLAYABLE: &[&str] = &[
    "3g2", "3gp", "avi", "flv", "ivf", "m2ts", "m4v", "mj2", "mkv", "mov", "mp4", "mpeg", "mpg",
    "mxf", "ogv", "rmvb", "ts", "webm", "wmv", "y4m", "aac", "ac3", "aiff", "ape", "au", "dff",
    "dsf", "dts", "eac3", "flac", "m4a", "mka", "mp1", "mp2", "mp3", "mpc", "oga", "ogg", "ogm",
    "opus", "tak", "thd", "tta", "wav", "wma", "wv", "mts", "vob", "divx", "asf", "f4v", "m2v",
];

/// Whether a file called `name` is one mpv plays, as video or audio.
pub(crate) fn is_playable(name: &Path) -> bool {
    name.extension().is_some_and(|extension| {
        let is_it = |playable: &&str| extension.eq_ignore_ascii_case(playable);
        PLAYABLE.iter().any(is_it)
    })
}

#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait FileDatabaseTrait: std::fmt::Debug + Send {
    /// The library folders are `folders` from now on, as the config names
    /// them. What was found in a folder that is none of them any more
    /// leaves the library at once, and only the folders that are new are
    /// scanned.
    fn change_folders(&mut self, folders: Vec<String>);
    /// Scans every library folder anew.
    fn start_update(&mut self);
    fn stop_update(&mut self);
    fn find_file(&self, filename: &str) -> Option<FileEntry>;
    fn all_files(&self) -> &FileStore;
    /// Opens `file`, to share it with the other users.
    fn open(&self, file: &FileEntry) -> OpeningFile;
    async fn event(&mut self) -> Option<FileDatabaseEvent>;
}

/// A file of the library on its way to be open.
pub type OpeningFile = BoxFuture<'static, std::io::Result<Box<dyn OpenFile>>>;

/// A file that is open, wherever the platform has it: what it takes to
/// share it.
pub trait OpenFile: AsyncRead + AsyncSeek + Send + Unpin {}

impl<T: AsyncRead + AsyncSeek + Send + Unpin> OpenFile for T {}

/// Where a library has a file, for its player to play it from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A path of the file system.
    Path(PathBuf),
    /// What the platform names a file by that has no path, as Android's
    /// `content://` does, the way the platform gave it.
    Uri(ArcStr),
}

impl From<PathBuf> for Location {
    fn from(path: PathBuf) -> Self {
        Self::Path(path)
    }
}

#[enum_dispatch(EventHandler)]
#[derive(Debug, Clone)]
pub enum FileDatabaseEvent {
    UpdateComplete,
    UpdateProgress,
}

/// The library is as it will stay until the next change of it.
#[derive(Debug, Clone, Copy)]
pub struct UpdateComplete {
    /// Whether a scan of the folders came to its end. Not when a scan was
    /// stopped, or when the library only lost the folders that were
    /// removed: nothing was scanned, and the chat says nothing of it.
    pub scanned: bool,
}

impl From<UpdateComplete> for PlayerMessage {
    fn from(_: UpdateComplete) -> Self {
        PlayerMessage::new(
            "Library scan finished",
            MessageSource::Internal,
            MessageLevel::Normal,
        )
    }
}

impl EventHandler for UpdateComplete {
    fn handle(self, model: &mut CoreModel) {
        trace!("database update complete");
        let database = Arc::new(model.database.all_files().clone());
        // what is known of a file may have changed where its name did not
        model.ui.send_modify(|ui| {
            ui.file_database_status = 1.0;
            ui.file_database = database;
        });
        if self.scanned {
            model.tell(PlayerMessage::from(self));
        }
        model.files_changed();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UpdateProgress {
    pub ratio: f32,
}

impl EventHandler for UpdateProgress {
    fn handle(self, model: &mut CoreModel) {
        trace!("database update progress");
        model
            .ui
            .send_if_modified(|ui| set(&mut ui.file_database_status, self.ratio));
    }
}

#[derive(Clone, Eq, PartialEq, Hash)]
pub struct FileEntry {
    inner: Arc<FileEntryInner>,
}

impl FuzzyEntry for FileEntry {
    fn key(&self) -> &str {
        self.file_name()
    }
}

impl std::fmt::Debug for FileEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl FileEntry {
    pub fn new(name: String, location: impl Into<Location>, modified: Option<SystemTime>) -> Self {
        FileEntryInner::new(name, location.into(), modified).into()
    }
}

impl Deref for FileEntry {
    type Target = FileEntryInner;

    fn deref(&self) -> &Self::Target {
        self.inner.deref()
    }
}

impl From<FileEntryInner> for FileEntry {
    fn from(value: FileEntryInner) -> Self {
        let inner = Arc::new(value);
        Self { inner }
    }
}

#[derive(Clone, Eq)]
pub struct FileEntryInner {
    location: Location,
    name: ArcStr,
    modified: Option<SystemTime>,
}

impl std::fmt::Debug for FileEntryInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileEntry")
            .field("location", &self.location)
            .field("name", &self.name)
            .field("modified", &self.modified)
            .finish()
    }
}

impl std::hash::Hash for FileEntryInner {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write(self.name.as_bytes())
    }
}

impl FileEntryInner {
    pub fn new(name: String, location: Location, modified: Option<SystemTime>) -> Self {
        Self {
            location,
            name: name.into(),
            modified,
        }
    }

    pub fn file_name(&self) -> &str {
        &self.name
    }

    pub fn file_name_arc(&self) -> ArcStr {
        self.name.clone()
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    pub fn modified(&self) -> Option<&SystemTime> {
        self.modified.as_ref()
    }
}

impl PartialEq for FileEntryInner {
    fn eq(&self, other: &Self) -> bool {
        self.name.eq(&other.name)
    }
}

#[derive(Debug, Clone, Default, Eq)]
pub struct FileStore {
    store: Vector<FileEntry>,
}

impl PartialEq for FileStore {
    fn eq(&self, other: &Self) -> bool {
        self.store.eq(&other.store)
    }
}

impl FileStore {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn find_file(&self, filename: &str) -> Option<FileEntry> {
        let index = self
            .store
            .binary_search_by(|f| f.file_name().cmp(filename))
            .ok()?;
        self.store.get(index).cloned()
    }

    pub fn iter(&self) -> im::vector::Iter<'_, FileEntry> {
        self.into_iter()
    }

    pub fn len(&self) -> usize {
        self.store.len()
    }

    pub fn fuzzy_search(&self, query: String) -> FuzzySearch<FileEntry> {
        FuzzySearch::new(query, self.clone())
    }
}

impl FuzzySearchable<FileEntry> for FileStore {
    fn fuzzy_search(&self, query: String) -> FuzzySearch<FileEntry> {
        FuzzySearch::new(query, self.clone())
    }

    fn len(&self) -> usize {
        self.store.len()
    }
}

impl<'a> IntoIterator for &'a FileStore {
    type Item = &'a FileEntry;

    type IntoIter = im::vector::Iter<'a, FileEntry>;

    fn into_iter(self) -> Self::IntoIter {
        self.store.iter()
    }
}

impl<'a> IntoParallelRefIterator<'a> for FileStore {
    type Iter = im::vector::rayon::ParIter<'a, FileEntry>;

    type Item = &'a FileEntry;

    fn par_iter(&'a self) -> Self::Iter {
        self.store.par_iter()
    }
}

impl FromIterator<FileEntry> for FileStore {
    fn from_iter<T: IntoIterator<Item = FileEntry>>(iter: T) -> Self {
        let mut store: Vector<_> = iter.into_iter().unique().collect();
        store.sort_by(|left, right| left.file_name().cmp(right.file_name()));
        Self { store }
    }
}
