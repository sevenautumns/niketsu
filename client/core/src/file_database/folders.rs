//! The library in folders of the file system.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use n0_future::task::JoinHandle;
use n0_future::time::Instant;
use tokio::fs::File;
use tracing::warn;

use self::updater::FileDatabaseUpdater;
use super::{
    FileDatabaseEvent, FileDatabaseTrait, FileEntry, FileStore, Location, OpenFile, OpeningFile,
    UpdateComplete,
};

mod updater;

const MAX_UPDATE_FREQUENCY: Duration = Duration::from_millis(100);

/// Opens the file at `path`.
pub fn open_path(path: PathBuf) -> OpeningFile {
    Box::pin(async {
        let file: Box<dyn OpenFile> = Box::new(File::open(path).await?);
        Ok(file)
    })
}

/// TODO rename after big merge to something which indicates that this only does the searching
#[derive(Debug, Default)]
pub struct FileDatabase {
    update: Option<JoinHandle<Vec<FileEntry>>>,
    progress: Arc<UpdateProgressTracker>,
    store: FileStore,
    paths: BTreeSet<PathBuf>,
    last_progress_event: Option<Instant>,
    stopped: bool,
    /// Whether what the running scan finds is added to the library, where
    /// a scan of every folder takes its place.
    adds: bool,
}

impl FileDatabase {
    pub fn new(folders: &[String]) -> Self {
        let mut db = FileDatabase {
            paths: folders.iter().map(PathBuf::from).collect(),
            ..Default::default()
        };
        db.start_update();
        db
    }

    /// Starts a scan of `folders`. What it finds is added to the library
    /// if it `adds`, and is the library otherwise.
    fn scan(&mut self, folders: impl Iterator<Item = PathBuf> + Send + 'static, adds: bool) {
        let progress = self.progress.clone();
        let update = FileDatabaseUpdater::update_all(folders, progress);
        self.last_progress_event = None;
        self.update = Some(n0_future::task::spawn(update));
        self.stopped = false;
        self.adds = adds;
    }

    /// Whether `file` lies in a library folder.
    fn holds(&self, file: &FileEntry) -> bool {
        let Location::Path(file) = file.location() else {
            return false;
        };
        self.paths.iter().any(|folder| file.starts_with(folder))
    }
}

#[derive(Debug, Default)]
struct UpdateProgressTracker {
    dirs_queued: AtomicUsize,
    dirs_finished: AtomicUsize,
}

impl UpdateProgressTracker {
    fn inc_queued(&self) {
        self.dirs_queued.fetch_add(1, Ordering::Relaxed);
    }

    fn inc_finished(&self) {
        self.dirs_finished.fetch_add(1, Ordering::Relaxed);
    }

    fn percent_complete(&self) -> f32 {
        let finished = self.dirs_finished.load(Ordering::Relaxed);
        let queued = self.dirs_queued.load(Ordering::Relaxed);
        if finished >= queued {
            return 1.0;
        }
        finished as f32 / queued as f32
    }
}

#[async_trait]
impl FileDatabaseTrait for FileDatabase {
    fn change_folders(&mut self, folders: Vec<String>) {
        let paths: BTreeSet<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
        let new: Vec<PathBuf> = paths.difference(&self.paths).cloned().collect();
        let fewer = self.paths.difference(&paths).next().is_some();
        self.paths = paths;
        if fewer {
            let stays = |file: &&FileEntry| self.holds(file);
            self.store = self.store.iter().filter(stays).cloned().collect();
        }
        if self.update.is_some() {
            // a scan is running, of the folders as they were: it starts
            // over with the folders as they are
            self.stop_update();
            self.start_update();
        } else if !new.is_empty() {
            self.scan(new.into_iter(), true);
        } else if fewer {
            // nothing to scan: the library is told as changed at once
            self.stopped = true;
        }
    }

    fn start_update(&mut self) {
        if self.update.is_some() {
            warn!("update already in progress");
            return;
        }
        self.scan(self.paths.clone().into_iter(), false);
    }

    fn stop_update(&mut self) {
        if let Some(update) = self.update.take() {
            self.progress = Arc::default();
            self.stopped = true;
            update.abort();
        }
    }

    fn find_file(&self, filename: &str) -> Option<FileEntry> {
        self.store.find_file(filename)
    }

    fn all_files(&self) -> &FileStore {
        &self.store
    }

    fn open(&self, file: &FileEntry) -> OpeningFile {
        match file.location().clone() {
            Location::Path(path) => open_path(path),
            // a library of folders finds none
            Location::Uri(uri) => {
                let error = std::io::Error::new(ErrorKind::Unsupported, uri.to_string());
                Box::pin(std::future::ready(Err(error)))
            }
        }
    }

    async fn event(&mut self) -> Option<FileDatabaseEvent> {
        // TODO REFACTOR
        if self.stopped {
            self.stopped = false;
            return Some(UpdateComplete { scanned: false }.into());
        }

        use crate::file_database::UpdateProgress as Prog;
        let updater = self.update.as_mut()?;

        let Some(last) = self.last_progress_event else {
            self.last_progress_event = Some(Instant::now());
            return Some(
                Prog {
                    ratio: self.progress.percent_complete(),
                }
                .into(),
            );
        };
        let remaining_time = MAX_UPDATE_FREQUENCY.saturating_sub(last.elapsed());
        if remaining_time.is_zero() {
            self.last_progress_event = Some(Instant::now());
            return Some(
                Prog {
                    ratio: self.progress.percent_complete(),
                }
                .into(),
            );
        }
        tokio::select! {
            update = updater => {
                match update {
                    Ok(found) if self.adds => {
                        let held = self.store.iter().cloned();
                        self.store = held.chain(found).collect();
                    }
                    Ok(found) => self.store = FileStore::from_iter(found),
                    Err(error) => warn!(%error, "update error"),
                };
                self.update.take();
                Some(UpdateComplete { scanned: true }.into())
            }
            _ = n0_future::time::sleep(remaining_time) => {
                self.last_progress_event = Some(Instant::now());
                Some(Prog {
                    ratio: self.progress.percent_complete(),
                }
                .into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::path::Path;

    use anyhow::Result;
    use tempfile::{TempDir, tempdir};
    use tokio::time::{Duration, sleep};

    use super::*;

    //TODO more test cases
    fn generate_test_dir(size: usize, fix: &str) -> Result<TempDir> {
        let tempdir = tempdir()?;
        let subdir = tempdir.path().join("TestFolder");
        std::fs::create_dir(&subdir)?;
        for i in 0..size {
            File::create(tempdir.path().join(format!("File_{i}_{fix}.mkv")))?;
            File::create(subdir.join(format!("{fix}_SubFile_{i}.mkv")))?;
        }
        Ok(tempdir)
    }

    /// A folder that holds the files `names`.
    fn folder(names: &[&str]) -> Result<TempDir> {
        let folder = tempdir()?;
        for name in names {
            File::create(folder.path().join(name))?;
        }
        Ok(folder)
    }

    /// Waits until the running scan is taken into the library, or the
    /// library is told as changed without one, and says which.
    async fn told(library: &mut FileDatabase) -> UpdateComplete {
        loop {
            match library.event().await {
                Some(FileDatabaseEvent::UpdateComplete(told)) => return told,
                Some(FileDatabaseEvent::UpdateProgress(_)) => {}
                None => panic!("nothing is scanned and nothing has changed"),
            }
        }
    }

    /// `folders` as the config names them.
    fn named(folders: &[&Path]) -> Vec<String> {
        let name = |folder: &&Path| folder.display().to_string();
        folders.iter().map(name).collect()
    }

    /// A library that has scanned `folders`.
    async fn scanned(folders: &[&Path]) -> FileDatabase {
        let mut library = FileDatabase::new(&named(folders));
        told(&mut library).await;
        library
    }

    fn names(library: &FileDatabase) -> Vec<&str> {
        let files = library.all_files().iter();
        files.map(|file| file.file_name()).collect()
    }

    #[tokio::test]
    async fn a_new_library_folder_is_scanned_and_the_others_are_not() -> Result<()> {
        let (shows, films) = (folder(&["a.mkv"])?, folder(&["b.mkv"])?);
        let mut library = scanned(&[shows.path()]).await;
        assert_eq!(names(&library), ["a.mkv"]);

        // gone from the disk: a scan of its folder would lose it
        std::fs::remove_file(shows.path().join("a.mkv"))?;
        library.change_folders(named(&[shows.path(), films.path()]));
        assert!(told(&mut library).await.scanned);
        assert_eq!(names(&library), ["a.mkv", "b.mkv"]);

        // a scan of every folder is what finds it gone
        library.start_update();
        told(&mut library).await;
        assert_eq!(names(&library), ["b.mkv"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_removed_library_folder_leaves_the_library_at_once() -> Result<()> {
        let (shows, films) = (folder(&["a.mkv"])?, folder(&["b.mkv"])?);
        let mut library = scanned(&[shows.path(), films.path()]).await;
        assert_eq!(names(&library), ["a.mkv", "b.mkv"]);

        library.change_folders(named(&[films.path()]));
        assert_eq!(names(&library), ["b.mkv"], "before anything is scanned");
        assert!(library.update.is_none(), "there is nothing to scan");
        // the library is told as changed, once, and not as scanned
        assert!(!told(&mut library).await.scanned);
        assert!(library.event().await.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn the_same_library_folders_again_are_nothing_to_do() -> Result<()> {
        let shows = folder(&["a.mkv"])?;
        let mut library = scanned(&[shows.path()]).await;
        library.change_folders(named(&[shows.path()]));
        assert!(library.update.is_none());
        assert!(library.event().await.is_none());
        assert_eq!(names(&library), ["a.mkv"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_stays_while_any_library_folder_holds_it() -> Result<()> {
        let shows = folder(&["a.mkv"])?;
        let season = shows.path().join("season");
        std::fs::create_dir(&season)?;
        File::create(season.join("s.mkv"))?;

        // found through both folders, and in the library once
        let mut library = scanned(&[shows.path(), &season]).await;
        assert_eq!(names(&library), ["a.mkv", "s.mkv"]);

        library.change_folders(named(&[shows.path()]));
        assert_eq!(names(&library), ["a.mkv", "s.mkv"]);
        library.change_folders(named(&[&season]));
        assert_eq!(names(&library), ["s.mkv"]);
        Ok(())
    }

    #[tokio::test]
    async fn folders_that_change_during_a_scan_are_all_scanned_anew() -> Result<()> {
        let (shows, films) = (folder(&["a.mkv"])?, folder(&["b.mkv"])?);
        // a scan of the first folder runs, and is not taken in yet
        let mut library = FileDatabase::new(&named(&[shows.path()]));
        library.change_folders(named(&[shows.path(), films.path()]));
        assert!(!library.adds, "what the new scan finds is the library");

        // what is told of is the scan that runs now
        told(&mut library).await;
        assert_eq!(names(&library), ["a.mkv", "b.mkv"]);
        Ok(())
    }

    #[tokio::test]
    async fn test_start_update() -> Result<()> {
        let dir = generate_test_dir(100, "fix")?;
        let dir2 = generate_test_dir(200, "fix")?;
        let dir3 = generate_test_dir(200, "suffix")?;
        let mut file_db = FileDatabase {
            update: Default::default(),
            progress: Arc::new(UpdateProgressTracker {
                dirs_queued: AtomicUsize::new(0),
                dirs_finished: AtomicUsize::new(0),
            }),
            store: Default::default(),
            paths: BTreeSet::from([dir.keep(), dir2.keep(), dir3.keep()]),
            last_progress_event: Default::default(),
            stopped: true,
            adds: false,
        };
        file_db.start_update();
        let result = file_db.update.expect("failed to create join handle").await;
        assert_eq!(result.expect("failed to get results").len(), 1000);
        assert!(!file_db.stopped, "stop variable should not be set");
        Ok(())
    }

    #[tokio::test]
    async fn test_stop_update() {
        let mut file_db = FileDatabase {
            update: Default::default(),
            progress: Arc::new(UpdateProgressTracker {
                dirs_queued: AtomicUsize::new(0),
                dirs_finished: AtomicUsize::new(0),
            }),
            store: Default::default(),
            paths: Default::default(),
            last_progress_event: Default::default(),
            stopped: false,
            adds: false,
        };
        file_db.update = Some(tokio::spawn(async move {
            sleep(Duration::from_secs(1)).await;
            Vec::new()
        }));
        file_db.stop_update();
        assert!(
            file_db.update.is_none(),
            "update handle should have stopped early"
        );
        assert!(file_db.stopped, "stop variable should be set");
        // a stopped scan did not finish, and says nothing of finishing
        assert!(!told(&mut file_db).await.scanned);
    }

    // #[test]
    // fn test_find_file() {
    //     let mut file_db = FileDatabase {
    //         update: Default::default(),
    //         progress: Arc::new(UpdateProgress {
    //             dirs_queued: AtomicUsize::new(0),
    //             dirs_finished: AtomicUsize::new(0),
    //         }),
    //         store: Default::default(),
    //         paths: Default::default(),
    //         last_progress_event: Default::default(),
    //     };
    //     let mut file = file_db.find_file("some_file");
    //     assert!(file.is_none(), "non-existent file is found?");

    //     file_db.store = FileStore::from_iter(["test/path/file".into(), "test/path/file2".into()]);
    //     file = file_db.find_file("file");
    //     assert!(!file.is_none());
    //     assert_eq!(file.unwrap(), PathBuf::from("test/path/file"));
    // }

    // #[test]
    // fn test_all_files() {
    //     let mut file_db = FileDatabase {
    //         update: Default::default(),
    //         progress: Arc::new(UpdateProgress {
    //             dirs_queued: AtomicUsize::new(0),
    //             dirs_finished: AtomicUsize::new(0),
    //         }),
    //         store: Default::default(),
    //         paths: Default::default(),
    //         last_progress_event: Default::default(),
    //     };
    //     let mut files = file_db.all_files();
    //     assert_eq!(files.len(), 0);

    //     file_db.store = FileStore::from_iter(["test/path/file".into(), "test/path/file2".into()]);
    //     files = file_db.all_files();
    //     assert_eq!(files.len(), 2);
    //     assert_eq!(
    //         files.iter().cloned().collect::<HashSet<_>>(),
    //         HashSet::<(String, PathBuf)>::from([
    //             ("file".into(), "test/path/file".into()),
    //             ("file2".into(), "test/path/file2".into())
    //         ])
    //     );
    // }
}
