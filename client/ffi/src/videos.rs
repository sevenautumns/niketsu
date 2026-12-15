//! The library of videos an app brings, where the platform has no folders
//! to scan by their paths.

use std::fmt;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use async_trait::async_trait;
use niketsu::file_database::{
    FileDatabaseEvent, FileDatabaseTrait, FileEntry, FileStore, Location, OpeningFile,
    UpdateComplete, UpdateProgress,
};
use niketsu::playlist::Video;
use tokio::fs::File;
use tokio::task::JoinHandle;
use tracing::warn;

/// Finds and opens videos: on Android in the document trees the user has let
/// the app into. No call may throw.
#[uniffi::export(with_foreign)]
pub trait Videos: Send + Sync {
    /// Every file in `folders`, as the settings name them, at any depth.
    /// niketsu leaves out what is no video. It may take its time: it has a
    /// thread to itself.
    fn scan(&self, folders: Vec<String>) -> Vec<VideoFile>;
    /// Opens the file `uri` for reading, to share it with other users, and
    /// gives its file descriptor, which is niketsu's to close: on Android
    /// `ParcelFileDescriptor.detachFd()`. Nothing if it cannot be opened.
    fn open(&self, uri: String) -> Option<i32>;
}

#[derive(uniffi::Record)]
pub struct VideoFile {
    pub name: String,
    /// What the player and [`Videos::open`] know the file by.
    pub uri: String,
    pub modified: Option<SystemTime>,
}

impl VideoFile {
    /// The entry of the file, if it is a video.
    fn entry(self) -> Option<FileEntry> {
        Video::of_file(Path::new(&self.name))?;
        let location = Location::Uri(self.uri.into());
        Some(FileEntry::new(self.name, location, self.modified))
    }
}

/// An app's library as core knows one. Every change of the folders scans
/// them all.
pub(crate) struct AppVideos {
    library: Arc<dyn Videos>,
    folders: Vec<String>,
    found: FileStore,
    scan: Option<JoinHandle<FileStore>>,
    /// What there is to tell before the scan has ended.
    news: Option<FileDatabaseEvent>,
}

impl fmt::Debug for AppVideos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppVideos")
            .field("folders", &self.folders)
            .finish_non_exhaustive()
    }
}

impl AppVideos {
    pub(crate) fn new(library: Arc<dyn Videos>, folders: Vec<String>) -> Self {
        let mut library = Self {
            library,
            folders,
            found: FileStore::default(),
            scan: None,
            news: None,
        };
        library.start_update();
        library
    }
}

#[async_trait]
impl FileDatabaseTrait for AppVideos {
    fn change_folders(&mut self, folders: Vec<String>) {
        self.folders = folders;
        self.scan = None;
        self.start_update();
    }

    fn start_update(&mut self) {
        if self.scan.is_some() {
            return warn!("update already in progress");
        }
        let library = self.library.clone();
        let folders = self.folders.clone();
        let scan = move || {
            let files = library.scan(folders).into_iter();
            files.filter_map(VideoFile::entry).collect()
        };
        self.scan = Some(tokio::task::spawn_blocking(scan));
        // how far it is, the app does not say
        self.news = Some(UpdateProgress { ratio: 0.0 }.into());
    }

    fn stop_update(&mut self) {
        if self.scan.take().is_some() {
            self.news = Some(UpdateComplete { scanned: false }.into());
        }
    }

    fn find_file(&self, filename: &str) -> Option<FileEntry> {
        self.found.find_file(filename)
    }

    fn all_files(&self) -> &FileStore {
        &self.found
    }

    fn open(&self, file: &FileEntry) -> OpeningFile {
        let library = self.library.clone();
        let uri = match file.location() {
            Location::Uri(uri) => uri.to_string(),
            Location::Path(path) => return Box::pin(File::open(path.clone())),
        };
        Box::pin(async move {
            let open = move || library.open(uri).ok_or(Error::from(ErrorKind::NotFound));
            let descriptor = tokio::task::spawn_blocking(open).await??;
            owned(descriptor)
        })
    }

    async fn event(&mut self) -> Option<FileDatabaseEvent> {
        if let Some(news) = self.news.take() {
            return Some(news);
        }
        match self.scan.as_mut()?.await {
            Ok(found) => self.found = found,
            Err(error) => warn!(%error, "the scan of the library failed"),
        }
        self.scan = None;
        Some(UpdateComplete { scanned: true }.into())
    }
}

/// The file of a descriptor the app has given away.
#[cfg(unix)]
fn owned(descriptor: i32) -> std::io::Result<File> {
    use std::os::fd::{FromRawFd, OwnedFd};

    if descriptor < 0 {
        return Err(Error::from(ErrorKind::InvalidInput));
    }
    // SAFETY: the app opened it and gave it away, as `Videos::open` asks
    let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
    Ok(File::from_std(descriptor.into()))
}

#[cfg(not(unix))]
fn owned(_descriptor: i32) -> std::io::Result<File> {
    Err(Error::from(ErrorKind::Unsupported))
}
