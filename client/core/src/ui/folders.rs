//! The folders a path that is being typed may go on to: what a field that
//! takes a library folder offers, in iced's settings, in the TUI's library
//! folders and on its command line (`client/ui/DESIGN.md` §7).
//!
//! What is typed is a folder and the start of a name in it: `/srv/vi` is
//! the folders of `/srv` whose names fit `vi`, found as the searches find,
//! in any case; those whose names start with it first, in the order of
//! their names. A path that starts with `~` is of the home folder, which
//! is written out in what is offered, so that the folder that is added is
//! one the library can be scanned from. A folder whose name starts with a
//! dot is offered once a dot is typed. Nothing typed fits nothing.

use std::future::Future;
use std::path::{Path, PathBuf, is_separator};
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::task::JoinHandle;

use crate::fuzzy::{self, FuzzyEntry};
use crate::ui::LISTED_AT_MOST;

/// A folder that fits a typed path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FittingFolder {
    /// The path of the folder, as it is put in place of what was typed.
    pub path: String,
    /// The characters of `path` that fit what was typed, counted in
    /// characters.
    pub hits: Vec<usize>,
}

/// The folders `typed` may go on to, those whose names start with what
/// is typed first, then those that fit best, as many as a front end
/// shows. It reads the file system: a front end asks for
/// them through [`FolderSearch`], which does not wait where it is asked.
pub fn fitting_folders(typed: &str) -> Vec<FittingFolder> {
    let home = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    fitting_in(typed, home.as_deref())
}

/// [`fitting_folders`], with `home` as the home folder.
fn fitting_in(typed: &str, home: Option<&Path>) -> Vec<FittingFolder> {
    let typed = written_out(typed, home);
    if typed.is_empty() {
        return Vec::new();
    }
    // the folder that is read, as typed, and the start of a name in it
    let (folder, start) = match typed.rfind(is_separator) {
        Some(at) => {
            let after = at + typed[at..].chars().next().map_or(1, char::len_utf8);
            typed.split_at(after)
        }
        None => ("", typed.as_str()),
    };
    let read = if folder.is_empty() { "." } else { folder };
    let Ok(entries) = std::fs::read_dir(read) else {
        return Vec::new();
    };
    let hidden_too = start.starts_with('.');
    let mut names: Vec<Name> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| hidden_too || !name.starts_with('.'))
        .map(Name)
        .collect();
    names.sort_by_key(|name| name.0.to_lowercase());
    let before = folder.chars().count();
    // those whose names start with what is typed first, in name order
    let lower = start.to_lowercase();
    let (first, rest): (Vec<Name>, Vec<Name>) = names
        .into_iter()
        .partition(|name| name.0.to_lowercase().starts_with(&lower));
    let typed_hits: Vec<usize> = (before..before + start.chars().count()).collect();
    let first = first.into_iter().map(|name| FittingFolder {
        path: format!("{folder}{}", name.0),
        hits: typed_hits.clone(),
    });
    let rest = fuzzy::best(rest, start)
        .into_iter()
        .map(|found| FittingFolder {
            path: format!("{folder}{}", found.entry.0),
            hits: found.hits.into_iter().map(|hit| before + hit).collect(),
        });
    first.chain(rest).take(LISTED_AT_MOST).collect()
}

/// The library folder to add for what was typed into a field for one:
/// without the spaces around it and without a separator at its end, a
/// `~` it starts with written out as the home folder. Nothing for an
/// empty line, and nothing for a folder that is one of `folders` already.
pub fn folder_to_add(typed: &str, folders: &[String]) -> Option<String> {
    let home = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    to_add_in(typed, folders, home.as_deref())
}

/// [`folder_to_add`], with `home` as the home folder.
fn to_add_in(typed: &str, folders: &[String], home: Option<&Path>) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let written = written_out(typed, home);
    // drops a separator at the end, a doubled one and a `.` in the middle
    let folder = Path::new(&written)
        .components()
        .collect::<PathBuf>()
        .to_string_lossy()
        .into_owned();
    let there = |existing: &String| Path::new(&folder) == Path::new(existing);
    (!folders.iter().any(there)).then_some(folder)
}

/// `typed`, with a `~` it starts with as the home folder written out.
fn written_out(typed: &str, home: Option<&Path>) -> String {
    let rest = typed.strip_prefix('~');
    let of_home = rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(is_separator));
    match (rest, home) {
        (Some(rest), Some(home)) if of_home => format!("{}{rest}", home.display()),
        _ => typed.to_string(),
    }
}

/// The name of a folder, as it is searched for.
#[derive(Debug, Clone)]
struct Name(String);

impl FuzzyEntry for Name {
    fn key(&self) -> &str {
        &self.0
    }
}

/// The folders a typed path may go on to, looked for away from the front
/// end: a folder of a share that does not answer holds up nothing else.
/// It answers [`fitting_folders`] of the path, or nothing if the look
/// failed.
#[derive(Debug)]
pub struct FolderSearch {
    typed: String,
    handle: JoinHandle<Vec<FittingFolder>>,
}

impl FolderSearch {
    /// Starts to look for the folders `typed` may go on to.
    pub fn new(typed: String) -> Self {
        let looked_for = typed.clone();
        let handle = tokio::task::spawn_blocking(move || fitting_folders(&looked_for));
        Self { typed, handle }
    }

    /// The path that is looked for.
    pub fn typed(&self) -> &str {
        &self.typed
    }
}

impl Future for FolderSearch {
    type Output = Vec<FittingFolder>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.handle)
            .poll(cx)
            .map(|found| found.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    /// A folder of its own, holding the folders `names` and a file.
    fn folder(names: &[&str]) -> TempDir {
        let root = tempfile::tempdir().expect("a folder of its own");
        for name in names {
            fs::create_dir_all(root.path().join(name)).expect("a folder in it");
        }
        fs::write(root.path().join("Harbour Lights - 01.mkv"), b"").expect("a file in it");
        root
    }

    fn path(root: &TempDir) -> String {
        root.path().display().to_string()
    }

    fn paths(found: Vec<FittingFolder>) -> Vec<String> {
        found.into_iter().map(|found| found.path).collect()
    }

    #[test]
    fn the_folders_of_a_typed_folder_are_offered_by_name_and_no_file() {
        let root = folder(&["videos", "Music", "anime"]);
        let typed = format!("{}/", path(&root));
        assert_eq!(
            paths(fitting_in(&typed, None)),
            [
                format!("{typed}anime"),
                format!("{typed}Music"),
                format!("{typed}videos")
            ]
        );
    }

    #[test]
    fn the_start_of_a_name_is_found_as_a_search_finds_in_any_case() {
        let root = folder(&["videos", "Music", "anime", "video archive"]);
        let typed = format!("{}/VID", path(&root));
        let found = fitting_in(&typed, None);
        let base = path(&root);
        // those that fit as well as each other in the order of their names
        assert_eq!(
            paths(found.clone()),
            [format!("{base}/video archive"), format!("{base}/videos")]
        );
        // the hits are counted in the whole path
        let before = base.chars().count() + 1;
        assert_eq!(found[0].hits, [before, before + 1, before + 2]);
    }

    #[test]
    fn names_that_start_with_what_is_typed_come_first() {
        // the matcher alone puts `v_id` before `Vids`
        let root = folder(&["My Videos", "videos", "Vids", "archive-vid", "v_id"]);
        let base = path(&root);
        let found = fitting_in(&format!("{base}/vid"), None);
        assert_eq!(
            paths(found[..2].to_vec()),
            [format!("{base}/videos"), format!("{base}/Vids")]
        );
        let mut others = paths(found[2..].to_vec());
        others.sort();
        assert_eq!(
            others,
            [
                format!("{base}/My Videos"),
                format!("{base}/archive-vid"),
                format!("{base}/v_id")
            ]
        );
        let before = base.chars().count() + 1;
        assert_eq!(found[1].hits, [before, before + 1, before + 2]);
    }

    #[test]
    fn a_folder_of_a_folder_is_offered_once_it_is_typed() {
        let root = folder(&["videos/anime", "videos/films"]);
        let typed = format!("{}/videos/f", path(&root));
        assert_eq!(
            paths(fitting_in(&typed, None)),
            [format!("{}/videos/films", path(&root))]
        );
    }

    #[test]
    fn a_hidden_folder_is_offered_once_a_dot_is_typed() {
        let root = folder(&["videos", ".cache"]);
        let base = path(&root);
        assert_eq!(
            paths(fitting_in(&format!("{base}/"), None)),
            [format!("{base}/videos")]
        );
        assert_eq!(
            paths(fitting_in(&format!("{base}/."), None)),
            [format!("{base}/.cache")]
        );
    }

    #[test]
    fn the_home_folder_is_written_out() {
        let home = folder(&["Videos", "Documents"]);
        let base = path(&home);
        assert_eq!(
            paths(fitting_in("~/Vid", Some(home.path()))),
            [format!("{base}/Videos")]
        );
        // a name that starts with ~ is a name
        assert_eq!(written_out("~alice/x", Some(home.path())), "~alice/x");
        assert_eq!(written_out("~", Some(home.path())), base);
        assert_eq!(written_out("~/", None), "~/");
    }

    #[test]
    fn nothing_typed_and_a_folder_that_is_not_there_fit_nothing() {
        assert_eq!(fitting_in("", None), []);
        let root = folder(&["videos"]);
        let typed = format!("{}/films/", path(&root));
        assert_eq!(fitting_in(&typed, None), []);
    }

    #[test]
    fn as_many_folders_are_offered_as_a_list_shows() {
        let root = tempfile::tempdir().expect("a folder of its own");
        for number in 0..=LISTED_AT_MOST {
            fs::create_dir(root.path().join(format!("{number:04}"))).expect("a folder");
        }
        let typed = format!("{}/", path(&root));
        assert_eq!(fitting_in(&typed, None).len(), LISTED_AT_MOST);
    }

    #[test]
    fn a_folder_to_add_is_what_was_typed_cleaned() {
        let home = Path::new("/home/alice");
        let folders = ["/srv/videos/".to_string()];
        let cases = [
            ("", None),
            ("   ", None),
            (" /srv/films/ ", Some("/srv/films")),
            ("/", Some("/")),
            ("videos/", Some("videos")),
            ("~/Videos", Some("/home/alice/Videos")),
            ("/srv/videos", None),
            ("/srv//videos/", None),
        ];
        for (typed, added) in cases {
            assert_eq!(
                to_add_in(typed, &folders, Some(home)).as_deref(),
                added,
                "{typed:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_search_answers_what_was_typed() {
        let root = folder(&["videos"]);
        let typed = format!("{}/v", path(&root));
        let search = FolderSearch::new(typed.clone());
        assert_eq!(search.typed(), typed);
        assert_eq!(paths(search.await), [format!("{}/videos", path(&root))]);
    }
}
