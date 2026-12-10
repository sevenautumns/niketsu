//! A line of the command line: the action it names, what that is done to,
//! and what fits what is typed so far.
//!
//! An action is typed as its label reads, in any case, and what it is
//! done to follows the label (`client/ui/DESIGN.md` §7). Moving around is
//! done with keys and is not typed: an action of [`Scope::Movement`] is no
//! command.

use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::{self, FuzzyEntry};
use niketsu_core::playlist::Playlist;
use niketsu_core::ui::{Action, FittingFolder, Scope, Timespan};
use niketsu_core::util::FuzzyResult;
use strum::IntoEnumIterator;

use crate::theme::ThemeSelection;

/// Every action that can be typed, in the order of [`Action::ALL`].
pub fn commands() -> impl Iterator<Item = Action> {
    let typed = |action: &Action| action.scope() != Scope::Movement;
    Action::ALL.iter().copied().filter(typed)
}

/// The command `line` starts with, and the byte its label ends at.
///
/// A label is a word, not the start of one, and of two labels that fit,
/// the longer one is meant: "remove folder" is not "remove" of a video
/// called "folder".
fn named(line: &str) -> Option<(Action, usize)> {
    let start = line.len() - line.trim_start().len();
    let typed = &line[start..];
    let fits = |action: Action| {
        let label = action.label();
        let head = typed.get(..label.len())?;
        let after = &typed[label.len()..];
        let ends = after.is_empty() || after.starts_with(char::is_whitespace);
        (head.eq_ignore_ascii_case(label) && ends).then_some((action, start + label.len()))
    };
    commands()
        .filter_map(fits)
        .max_by_key(|(action, _)| action.label().len())
}

/// The action a line of the command line starts with, and what follows
/// it, without the spaces around.
pub fn typed(line: &str) -> Option<(Action, &str)> {
    let (action, end) = named(line)?;
    Some((action, line[end..].trim()))
}

/// The words that follow a typed action, where each is something of its
/// own: a room, a password. Words are parted by spaces, and one that is
/// written in double quotes may hold spaces itself: `"movie night" secret`
/// is two. Nothing, if a quote is opened and not closed.
pub fn words(rest: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = rest.trim_start();
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        words.push(word.to_string());
        rest = after.trim_start();
    }
    Some(words)
}

/// What a command is done to, typed after its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// Nothing: it does what its key does.
    Nothing,
    /// Something nothing is offered for: a message, a room, an address, a
    /// number, words to search for.
    Text,
    /// A folder of the file system, by its path.
    Folder,
    /// A video of the playlist, by its name.
    PlaylistVideo,
    /// A video of the library, or any name or URL.
    LibraryVideo,
    /// A library folder.
    LibraryFolder,
    /// A theme of the TUI, by its name.
    Theme,
    /// A time span of the recently added videos, by its label.
    Timespan,
}

/// What `action` is done to when it is typed.
pub const fn takes(action: Action) -> Takes {
    match action {
        Action::SendMessage
        | Action::JoinRoom
        | Action::SetRelay
        | Action::SetPort
        | Action::SearchLibrary
        | Action::SearchPlaylist => Takes::Text,
        Action::AddLibraryFolder => Takes::Folder,
        Action::Play | Action::Remove | Action::Move | Action::GoToVideo => Takes::PlaylistVideo,
        Action::AddToPlaylist => Takes::LibraryVideo,
        Action::RemoveLibraryFolder => Takes::LibraryFolder,
        Action::ChooseTheme => Takes::Theme,
        Action::ChooseTimespan => Takes::Timespan,
        Action::SetReady
        | Action::ShareVideo
        | Action::StopSharing
        | Action::StreamFromUser
        | Action::AddFromClipboard
        | Action::ExtendSelection
        | Action::GoToPlaying
        | Action::UndoPlaylistChange
        | Action::RedoPlaylistChange
        | Action::OpenLibraryFolders
        | Action::RescanLibrary
        | Action::StopScan
        | Action::ShowRecentlyAdded
        | Action::OpenSavedPlaylists
        | Action::OpenSettings
        | Action::SetJoinOnStart
        | Action::SetKeepSharing
        | Action::RestoreDefaults
        | Action::OpenHelp
        | Action::FilterHelp
        | Action::OpenMenu
        | Action::OpenCommandLine
        | Action::CopyVideos
        | Action::PasteVideos
        | Action::ReverseSelection
        | Action::CopyName
        | Action::ShowFullName
        | Action::Quit
        | Action::MoveUp
        | Action::MoveDown
        | Action::MoveLeft
        | Action::MoveRight
        | Action::PageUp
        | Action::PageDown
        | Action::MoveToFirst
        | Action::MoveToLast
        | Action::FocusNext
        | Action::FocusPrevious
        | Action::Open
        | Action::Confirm
        | Action::Back
        | Action::Complete
        | Action::EarlierLines => Takes::Nothing,
    }
}

/// What the end of a line is the typing of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing<'a> {
    /// An action: `text` is what is typed of its label, from byte `from`
    /// of the line on.
    Action { from: usize, text: &'a str },
    /// What `action` is done to: `text`, from byte `from` of the line on.
    /// A label is followed by a space before what it is done to is typed.
    Argument {
        action: Action,
        from: usize,
        text: &'a str,
    },
}

/// What the end of `line` is the typing of.
pub fn typing(line: &str) -> Typing<'_> {
    if let Some((action, end)) = named(line) {
        let after = &line[end..];
        let text = after.trim_start();
        if text.len() < after.len() {
            let from = line.len() - text.len();
            return Typing::Argument { action, from, text };
        }
    }
    let text = line.trim_start();
    let from = line.len() - text.len();
    Typing::Action { from, text }
}

/// Something that fits what is typed at the end of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The byte of the line from which on it takes the place of what is
    /// typed.
    pub from: usize,
    /// What it puts there.
    pub text: String,
    /// The characters of `text` that fit what is typed, counted in
    /// characters.
    pub hits: Vec<usize>,
    /// The action it names, if it names one.
    pub action: Option<Action>,
}

impl Candidate {
    /// `line` with this in place of what is typed at its end.
    pub fn taken(&self, line: &str) -> String {
        let kept = line.get(..self.from).unwrap_or(line);
        format!("{kept}{}", self.text)
    }

    fn of<E: FuzzyEntry>(from: usize, found: FuzzyResult<E>, action: Option<Action>) -> Self {
        Self {
            from,
            text: found.entry.key().to_string(),
            hits: found.hits,
            action,
        }
    }

    /// The videos of the library a search found, for what is typed from
    /// byte `from` on.
    pub fn of_library(from: usize, found: Vec<FuzzyResult<FileEntry>>) -> Vec<Self> {
        let found = found.into_iter();
        found.map(|found| Self::of(from, found, None)).collect()
    }

    /// The folders a typed path may go on to, for what is typed from byte
    /// `from` on.
    pub fn of_folders(from: usize, found: Vec<FittingFolder>) -> Vec<Self> {
        let candidate = |found: FittingFolder| Self {
            from,
            text: found.path,
            hits: found.hits,
            action: None,
        };
        found.into_iter().map(candidate).collect()
    }
}

/// A name the command line offers that core has no type for.
#[derive(Debug, Clone)]
struct Name(String);

impl FuzzyEntry for Name {
    fn key(&self) -> &str {
        &self.0
    }
}

/// What the TUI has now that a command can be done to, by its name.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    pub playlist: &'a Playlist,
    pub folders: &'a [String],
}

/// What fits what is typed at the end of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fits {
    /// These, the best first; none if nothing does.
    These(Vec<Candidate>),
    /// `before`, then the videos of the library that fit `query`, from byte
    /// `from` of the line on: the library is searched first.
    Library {
        before: Vec<Candidate>,
        from: usize,
        query: String,
    },
    /// `before`, then the folders the path `typed` may go on to, from byte
    /// `from` of the line on: they are looked for first.
    Folders {
        before: Vec<Candidate>,
        from: usize,
        typed: String,
    },
    /// Nothing is offered: what is typed is the user's own.
    Nothing,
}

/// What fits what is typed at the end of `line`: the actions whose labels
/// fit it, or what the action it names can be done to.
///
/// While what an action is done to is typed, the actions whose labels go
/// on as the line does come first: "remove f" may be on its way to
/// "remove folder".
pub fn fits(line: &str, names: Names) -> Fits {
    let (action, from, text) = match typing(line) {
        Typing::Action { from, text } => {
            let found = fuzzy::best(commands(), text);
            let action = |found: FuzzyResult<Action>| {
                let action = found.entry;
                Candidate::of(from, found, Some(action))
            };
            return Fits::These(found.into_iter().map(action).collect());
        }
        Typing::Argument { action, from, text } => (action, from, text),
    };
    let mut before = going_on(line);
    let found = |names: Vec<String>| -> Vec<Candidate> {
        let found = fuzzy::best(names.into_iter().map(Name), text).into_iter();
        found
            .map(|found| Candidate::of(from, found, None))
            .collect()
    };
    let after = match takes(action) {
        Takes::Nothing | Takes::Text if before.is_empty() => return Fits::Nothing,
        Takes::Nothing | Takes::Text => vec![],
        Takes::LibraryVideo => {
            let query = text.to_string();
            return Fits::Library {
                before,
                from,
                query,
            };
        }
        Takes::Folder => {
            let typed = text.to_string();
            return Fits::Folders {
                before,
                from,
                typed,
            };
        }
        Takes::PlaylistVideo => {
            let videos = names.playlist.iter().cloned();
            let found = fuzzy::best(videos, text).into_iter();
            found
                .map(|found| Candidate::of(from, found, None))
                .collect()
        }
        Takes::LibraryFolder => found(names.folders.to_vec()),
        Takes::Theme => found(
            ThemeSelection::iter()
                .map(|theme| theme.to_string())
                .collect(),
        ),
        Takes::Timespan => found(
            Timespan::ALL
                .iter()
                .map(|span| span.label().into())
                .collect(),
        ),
    };
    before.extend(after);
    Fits::These(before)
}

/// The commands whose labels go on as `line` does, longer than it.
fn going_on(line: &str) -> Vec<Candidate> {
    let typed = line.trim_start();
    let from = line.len() - typed.len();
    let hits: Vec<usize> = (0..typed.chars().count()).collect();
    let goes_on = move |action: &Action| {
        let label = action.label();
        let head = label.get(..typed.len());
        label.len() > typed.len() && head.is_some_and(|head| head.eq_ignore_ascii_case(typed))
    };
    let candidate = |action: Action| Candidate {
        from,
        text: action.label().to_string(),
        hits: hits.clone(),
        action: Some(action),
    };
    commands().filter(goes_on).map(candidate).collect()
}

/// The theme called `name`, in any case.
pub fn theme(name: &str) -> Option<ThemeSelection> {
    ThemeSelection::iter().find(|theme| theme.to_string().eq_ignore_ascii_case(name))
}

/// The time span whose label is `name`, in any case.
pub fn timespan(name: &str) -> Option<Timespan> {
    let named = |span: &&Timespan| span.label().eq_ignore_ascii_case(name);
    Timespan::ALL.iter().find(named).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "Harbour Lights - 01.mkv";
    const SECOND: &str = "Harbour Lights - 02.mkv";
    const ACCENTED: &str = "Señorita Ōkami - 01.mkv";

    fn playlist() -> Playlist {
        Playlist::from_iter([FIRST, SECOND, ACCENTED])
    }

    fn folders() -> Vec<String> {
        vec!["/srv/videos".to_string(), "/home/alice/Videos".to_string()]
    }

    /// The texts of what fits `line`, the best first.
    fn offered(line: &str) -> Vec<String> {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        match fits(line, names) {
            Fits::These(these) => these.into_iter().map(|c| c.text).collect(),
            other => panic!("{line:?} offers {other:?}"),
        }
    }

    fn label(action: Action) -> String {
        action.label().to_string()
    }

    #[test]
    fn an_action_is_typed_as_its_label_reads() {
        for action in commands() {
            assert_eq!(typed(action.label()), Some((action, "")), "{action:?}");
        }
        assert_eq!(typed("rescan library"), Some((Action::RescanLibrary, "")));
        assert_eq!(typed("  Stop Scan  "), Some((Action::StopScan, "")));
        assert_eq!(typed("rescan"), None);
        assert_eq!(typed(""), None);
    }

    #[test]
    fn moving_around_is_not_typed() {
        assert_eq!(typed("move up"), Some((Action::Move, "up")));
        assert_eq!(typed("back"), None);
        assert_eq!(typed("complete"), None);
        assert!(commands().all(|action| action.scope() != Scope::Movement));
    }

    #[test]
    fn a_word_in_quotes_may_hold_spaces() {
        let words = |rest| words(rest).map(|words| words.join("|"));
        assert_eq!(words("matinee"), Some("matinee".into()));
        assert_eq!(words("  matinee   secret "), Some("matinee|secret".into()));
        assert_eq!(words(r#""movie night""#), Some("movie night".into()));
        assert_eq!(
            words(r#""movie night" "open sesame""#),
            Some("movie night|open sesame".into())
        );
        assert_eq!(
            words(r#"matinee "open sesame""#),
            Some("matinee|open sesame".into())
        );
        // a room may be called nothing, and so may its password
        assert_eq!(words(r#""" """#), Some("|".into()));
        assert_eq!(words(""), Some(String::new()));
        // a quote that is not closed is no word
        assert_eq!(words(r#""movie night"#), None);
    }

    #[test]
    fn what_follows_a_typed_action_is_kept_as_typed() {
        assert_eq!(
            typed("send message hello  big world"),
            Some((Action::SendMessage, "hello  big world"))
        );
        assert_eq!(
            typed("remove Señorita Ōkami - 01.mkv"),
            Some((Action::Remove, "Señorita Ōkami - 01.mkv"))
        );
        // the longer label wins
        assert_eq!(
            typed("remove folder"),
            Some((Action::RemoveLibraryFolder, ""))
        );
        // a label is a word, not the start of one
        assert_eq!(typed("removed"), None);
        assert_eq!(typed("Señ"), None);
    }

    #[test]
    fn a_label_is_typed_until_a_space_follows_it() {
        assert_eq!(typing(""), Typing::Action { from: 0, text: "" });
        assert_eq!(
            typing("  re"),
            Typing::Action {
                from: 2,
                text: "re"
            }
        );
        assert_eq!(
            typing("remove"),
            Typing::Action {
                from: 0,
                text: "remove"
            }
        );
        assert_eq!(
            typing("remove "),
            Typing::Argument {
                action: Action::Remove,
                from: 7,
                text: ""
            }
        );
        assert_eq!(
            typing("Remove  Harb"),
            Typing::Argument {
                action: Action::Remove,
                from: 8,
                text: "Harb"
            }
        );
        assert_eq!(
            typing("remove folder /srv"),
            Typing::Argument {
                action: Action::RemoveLibraryFolder,
                from: 14,
                text: "/srv"
            }
        );
    }

    #[test]
    fn with_nothing_typed_every_command_fits_in_its_order() {
        let all: Vec<String> = commands().map(label).collect();
        assert_eq!(offered(""), all);
    }

    #[test]
    fn the_actions_that_fit_best_come_first() {
        assert_eq!(offered("rescan")[0], label(Action::RescanLibrary));
        // in any case, and fuzzily, as the searches are
        assert_eq!(offered("STOP SC")[0], label(Action::StopScan));
        assert_eq!(offered("rsclib")[0], label(Action::RescanLibrary));
        assert_eq!(offered("xyzzy"), Vec::<String>::new());
    }

    #[test]
    fn a_label_typed_whole_is_offered_with_those_that_go_on() {
        let offered = offered("remove");
        assert_eq!(offered[0], label(Action::Remove));
        assert!(offered.contains(&label(Action::RemoveLibraryFolder)));
    }

    #[test]
    fn a_video_of_the_playlist_is_offered_for_what_is_done_to_one() {
        for action in [
            Action::Play,
            Action::Remove,
            Action::Move,
            Action::GoToVideo,
        ] {
            let line = format!("{} ", action.label());
            let offered = offered(&line);
            let videos: Vec<&str> = offered
                .iter()
                .map(String::as_str)
                .filter(|text| !text.starts_with(action.label()))
                .collect();
            assert_eq!(videos, [FIRST, SECOND, ACCENTED], "{line:?}");
        }
        assert_eq!(offered("play kami"), [ACCENTED]);
        assert_eq!(offered("go to video 02")[0], SECOND);
    }

    #[test]
    fn the_longer_label_comes_before_what_the_shorter_is_done_to() {
        assert_eq!(
            offered("remove "),
            [
                label(Action::RemoveLibraryFolder),
                FIRST.into(),
                SECOND.into(),
                ACCENTED.into()
            ]
        );
        assert_eq!(offered("remove f"), [label(Action::RemoveLibraryFolder)]);
        // and the line is the label's once it is taken
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        let Fits::These(these) = fits("  remove ", names) else {
            panic!("nothing fits");
        };
        assert_eq!(these[0].taken("  remove "), "  Remove folder");
        assert_eq!(these[1].taken("  remove "), format!("  remove {FIRST}"));
    }

    #[test]
    fn folders_themes_and_time_spans_are_offered_by_their_names() {
        assert_eq!(offered("remove folder "), folders());
        assert_eq!(offered("remove folder alice"), ["/home/alice/Videos"]);
        assert_eq!(offered("theme gruvbox dark")[0], "Gruvbox Dark");
        assert_eq!(
            offered("time span "),
            ["Past day", "Past week", "Past month"]
        );
        assert_eq!(offered("time span week"), ["Past week"]);
    }

    #[test]
    fn what_is_the_users_own_is_offered_nothing() {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        for line in [
            "send message hello",
            "join room matinee",
            "port 7766",
            "rescan library now",
        ] {
            assert_eq!(fits(line, names), Fits::Nothing, "{line:?}");
        }
    }

    #[test]
    fn the_library_is_searched_for_what_is_added() {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        assert_eq!(
            fits("add to playlist harb", names),
            Fits::Library {
                before: vec![],
                from: 16,
                query: "harb".to_string()
            }
        );
    }

    #[test]
    fn the_file_system_is_looked_at_for_a_folder_that_is_added() {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        assert_eq!(
            fits("add folder ~/Vid", names),
            Fits::Folders {
                before: vec![],
                from: 11,
                typed: "~/Vid".to_string()
            }
        );
    }

    #[test]
    fn a_taken_candidate_keeps_what_was_typed_before_it() {
        let candidate = Candidate {
            from: 5,
            text: FIRST.to_string(),
            hits: vec![],
            action: None,
        };
        assert_eq!(candidate.taken("play Harb"), format!("play {FIRST}"));
        // whatever is in its place since
        assert_eq!(
            candidate.taken(&format!("play {SECOND}")),
            format!("play {FIRST}")
        );
    }

    #[test]
    fn themes_and_time_spans_are_named_in_any_case() {
        assert_eq!(theme("tokyo night"), Some(ThemeSelection::TokyoNight));
        assert_eq!(theme("Nord"), Some(ThemeSelection::Nord));
        assert_eq!(theme("Mauve"), None);
        assert_eq!(timespan("past WEEK"), Some(Timespan::Week));
        assert_eq!(timespan("week"), None);
    }
}
