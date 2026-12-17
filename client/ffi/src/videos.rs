//! The library of videos an app brings, where the platform has no folders
//! to scan by their paths.

use std::fmt;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use async_trait::async_trait;
use niketsu::file_database::{
    FileDatabaseEvent, FileDatabaseTrait, FileEntry, FileStore, Location, OpenFile, OpeningFile,
    UpdateComplete, UpdateProgress, open_path,
};
use niketsu::playlist::Video;
use tokio::fs::File;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::warn;

/// Finds and opens videos: on Android in the document trees the user has let
/// the app into. No call may throw.
#[uniffi::export(with_foreign)]
pub trait Videos: Send + Sync {
    /// Every file in `folders`, as the settings name them, at any depth.
    /// niketsu leaves out what is no video. It may take its time: it has a
    /// thread to itself, and tells `scan` how far it is.
    fn scan(&self, folders: Vec<String>, scan: Arc<Scan>) -> Vec<VideoFile>;
    /// Opens the file `uri` for reading, to share it with other users, and
    /// gives its file descriptor, which is niketsu's to close: on Android
    /// `ParcelFileDescriptor.detachFd()`. Nothing if it cannot be opened.
    fn open(&self, uri: String) -> Option<i32>;
}

/// A running scan, as the app's library tells of it: the percent that are
/// done.
#[derive(uniffi::Object)]
pub struct Scan(watch::Sender<u8>);

#[uniffi::export]
impl Scan {
    /// `listed` of the `known` folders have been looked into. The more are
    /// looked into, the more may be known.
    pub fn progress(&self, listed: u32, known: u32) {
        let percent = u64::from(listed) * 100 / u64::from(known.max(1));
        // it is done once its videos are there
        let percent = percent.min(99) as u8;
        self.0
            .send_if_modified(|told| std::mem::replace(told, percent) != percent);
    }

    /// Whether nobody waits for what it finds any more, so that it may end.
    pub fn stopped(&self) -> bool {
        self.0.is_closed()
    }
}

/// A scan from the side of who waits for it. It stops when this is dropped.
struct Running {
    found: JoinHandle<FileStore>,
    percent: watch::Receiver<u8>,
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
    scan: Option<Running>,
    /// Whether it is still to be told that a scan was stopped.
    stopped: bool,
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
            stopped: false,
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
        let (told, mut percent) = watch::channel(0);
        // that it has begun is the first there is to tell
        percent.mark_changed();
        let scan = move || {
            let files = library.scan(folders, Arc::new(Scan(told))).into_iter();
            files.filter_map(VideoFile::entry).collect()
        };
        let found = tokio::task::spawn_blocking(scan);
        self.scan = Some(Running { found, percent });
        self.stopped = false;
    }

    fn stop_update(&mut self) {
        self.stopped |= self.scan.take().is_some();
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
            Location::Path(path) => return open_path(path.clone()),
        };
        Box::pin(async move {
            let open = move || library.open(uri).ok_or(Error::from(ErrorKind::NotFound));
            let descriptor = tokio::task::spawn_blocking(open).await??;
            let file: Box<dyn OpenFile> = Box::new(owned(descriptor)?);
            Ok(file)
        })
    }

    async fn event(&mut self) -> Option<FileDatabaseEvent> {
        if std::mem::take(&mut self.stopped) {
            return Some(UpdateComplete { scanned: false }.into());
        }
        let scan = self.scan.as_mut()?;
        tokio::select! {
            found = &mut scan.found => match found {
                Ok(found) => self.found = found,
                Err(error) => warn!(%error, "the scan of the library failed"),
            },
            Ok(()) = scan.percent.changed() => {
                let ratio = f32::from(*scan.percent.borrow_and_update()) / 100.0;
                return Some(UpdateProgress { ratio }.into());
            }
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

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, mpsc};

    use super::*;

    /// A library whose scan goes on at each word of the test: it looks into
    /// as many folders as the word says.
    struct Told(Mutex<mpsc::Receiver<u32>>, mpsc::Sender<bool>);

    impl Videos for Told {
        fn scan(&self, _: Vec<String>, scan: Arc<Scan>) -> Vec<VideoFile> {
            let words = self.0.lock().unwrap();
            while let Ok(listed) = words.recv() {
                scan.progress(listed, 4);
                self.1.send(scan.stopped()).unwrap();
                if listed == 4 || scan.stopped() {
                    break;
                }
            }
            let file = |name: &str| VideoFile {
                name: name.to_string(),
                uri: format!("content://{name}"),
                modified: None,
            };
            vec![file("Night Ferry.mkv"), file("notes.txt")]
        }

        fn open(&self, _: String) -> Option<i32> {
            None
        }
    }

    fn library() -> (AppVideos, mpsc::Sender<u32>, mpsc::Receiver<bool>) {
        let (word, words) = mpsc::channel();
        let (answer, answers) = mpsc::channel();
        let library = Told(Mutex::new(words), answer);
        (AppVideos::new(Arc::new(library), vec![]), word, answers)
    }

    async fn ratio(library: &mut AppVideos) -> f32 {
        match library.event().await {
            Some(FileDatabaseEvent::UpdateProgress(progress)) => progress.ratio,
            other => panic!("{other:?} is no progress"),
        }
    }

    #[tokio::test]
    async fn a_scan_tells_how_far_it_is_until_its_videos_are_there() {
        let (mut library, word, _answers) = library();
        assert_eq!(ratio(&mut library).await, 0.0);
        word.send(1).unwrap();
        assert_eq!(ratio(&mut library).await, 0.25);
        word.send(4).unwrap();
        let done = loop {
            match library.event().await {
                Some(FileDatabaseEvent::UpdateProgress(told)) => assert!(told.ratio < 1.0),
                other => break other,
            }
        };
        assert!(matches!(
            done,
            Some(FileDatabaseEvent::UpdateComplete(UpdateComplete {
                scanned: true
            }))
        ));
        assert_eq!(library.all_files().len(), 1);
    }

    #[tokio::test]
    async fn a_stopped_scan_is_told_so_and_finds_nothing() {
        let (mut library, word, answers) = library();
        ratio(&mut library).await;
        library.stop_update();
        word.send(1).unwrap();
        assert!(answers.recv().unwrap());
        assert!(matches!(
            library.event().await,
            Some(FileDatabaseEvent::UpdateComplete(UpdateComplete {
                scanned: false
            }))
        ));
        assert_eq!(library.all_files().len(), 0);
    }
}
