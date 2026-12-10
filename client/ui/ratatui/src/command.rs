//! A line of the command line: the action it names, what that is done to,
//! and what fits what is typed so far.
//!
//! An action is typed as its label reads, in any case, and what it is
//! done to follows the label (`client/ui/DESIGN.md` §7). Moving around is
//! done with keys and is not typed: an action of [`Scope::Movement`] is no
//! command.

use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::{self, FuzzyEntry};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Action, FittingFolder, Kind, Parameter, Scope, Timespan};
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

/// A word typed after an action, and where it lies in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Word<'a> {
    /// What it says, without its quotes.
    text: &'a str,
    /// The byte it starts at, its opening quote included.
    start: usize,
    /// The byte after it, its closing quote included.
    end: usize,
    quoted: bool,
    /// Whether its quote is closed; a word without one is.
    closed: bool,
}

/// The words of `rest`, which starts at byte `offset` of the line. Words
/// are parted by spaces, and one written in double quotes may hold spaces
/// itself. A quote that is not closed runs to the end.
fn split(rest: &str, offset: usize) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut at = 0;
    while at < rest.len() {
        let skipped = rest[at..].len() - rest[at..].trim_start().len();
        at += skipped;
        if at >= rest.len() {
            break;
        }
        let tail = &rest[at..];
        let word = match tail.strip_prefix('"') {
            Some(quoted) => match quoted.split_once('"') {
                Some((text, _)) => Word {
                    text,
                    start: offset + at,
                    end: offset + at + text.len() + 2,
                    quoted: true,
                    closed: true,
                },
                None => Word {
                    text: quoted,
                    start: offset + at,
                    end: offset + rest.len(),
                    quoted: true,
                    closed: false,
                },
            },
            None => {
                let text = tail.split(char::is_whitespace).next().unwrap_or(tail);
                Word {
                    text,
                    start: offset + at,
                    end: offset + at + text.len(),
                    quoted: false,
                    closed: true,
                }
            }
        };
        at = word.end - offset;
        words.push(word);
    }
    words
}

/// The one parameter of `parameters` that is a name, and so takes the
/// words typed beyond what the action takes; none if there are several.
fn the_name(parameters: &[Parameter]) -> Option<usize> {
    let mut names = parameters
        .iter()
        .enumerate()
        .filter(|(_, parameter)| parameter.kind.is_name());
    let (index, _) = names.next()?;
    names.next().is_none().then_some(index)
}

/// What `action` is done to, as `rest` says it: a value for each of its
/// parameters that is typed, in their order. The one parameter that is a
/// name takes the words beyond what the action takes, as they are typed,
/// its spaces included: `move Harbour Lights - 01.mkv 3`. An optional
/// position is left off when the last word is no number. Nothing, if a
/// quote is not closed or the words do not part into what it takes.
pub fn arguments(action: Action, rest: &str) -> Option<Vec<String>> {
    let mut parameters = action.parameters();
    let words = split(rest, 0);
    if words.iter().any(|word| !word.closed) {
        return None;
    }
    let numbered = words
        .last()
        .is_some_and(|word| word.text.parse::<usize>().is_ok());
    if let Some((last, before)) = parameters.split_last()
        && last.optional
        && last.kind == Kind::Position
        && !numbered
    {
        parameters = before;
    }
    if words.len() <= parameters.len() {
        return Some(words.iter().map(|word| word.text.to_string()).collect());
    }
    let name = the_name(parameters)?;
    let beyond = words.len() - parameters.len();
    let (first, last) = (words[name], words[name + beyond]);
    let named = match first.start == last.start {
        true => first.text.to_string(),
        false => rest[first.start..last.end].to_string(),
    };
    let before = words[..name].iter().map(|word| word.text.to_string());
    let after = words[name + beyond + 1..]
        .iter()
        .map(|word| word.text.to_string());
    Some(before.chain([named]).chain(after).collect())
}

/// `action` as it is typed, what it is done to written as a function's
/// parameters are: a required one in angle brackets, an optional one in
/// square brackets. The label first, then one entry for each parameter.
pub fn signature(action: Action) -> (&'static str, Vec<String>) {
    let parameter = |parameter: &Parameter| match parameter.optional {
        true => format!("[{}]", parameter.name),
        false => format!("<{}>", parameter.name),
    };
    let parameters = action.parameters().iter().map(parameter).collect();
    (action.label(), parameters)
}

/// What the end of a line is the typing of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing<'a> {
    /// An action: `text` is what is typed of its label, from byte `from`
    /// of the line on.
    Action { from: usize, text: &'a str },
    /// The parameter `index` of what `action` is done to: `text`, from
    /// byte `from` of the line on. A label is followed by a space before
    /// what it is done to is typed. An index past the parameters is typed
    /// beyond what the action takes.
    Argument {
        action: Action,
        index: usize,
        from: usize,
        text: &'a str,
    },
}

/// What the end of `line` is the typing of.
///
/// While the one name an action takes is typed without quotes, all that
/// follows it is part of it: `move Harbour Li` is typing the video. Once
/// it is in quotes, the word after it is the next parameter.
pub fn typing(line: &str) -> Typing<'_> {
    let Some((action, end)) = named(line) else {
        let text = line.trim_start();
        let from = line.len() - text.len();
        return Typing::Action { from, text };
    };
    let after = &line[end..];
    if after.trim_start().len() == after.len() {
        let text = line.trim_start();
        let from = line.len() - text.len();
        return Typing::Action { from, text };
    }
    let words = split(after, end);
    let parameters = action.parameters();
    let name = the_name(parameters);
    let unquoted = |index: usize| words.get(index).is_some_and(|word| !word.quoted);
    if let Some(name) = name
        && unquoted(name)
        && words.len() > name
    {
        let from = words[name].start;
        let text = &line[from..];
        return Typing::Argument {
            action,
            index: name,
            from,
            text,
        };
    }
    let ended = line.ends_with(char::is_whitespace) && words.last().is_none_or(|word| word.closed);
    match (words.last(), ended) {
        (Some(word), false) => Typing::Argument {
            action,
            index: words.len() - 1,
            from: word.start,
            text: word.text,
        },
        _ => Typing::Argument {
            action,
            index: words.len(),
            from: line.len(),
            text: "",
        },
    }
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
    /// What it stands for, said beside it: the video at a position.
    pub note: Option<String>,
    /// Whether it is put in double quotes: a name that another parameter
    /// follows, so that the line goes on to that one.
    pub quoted: bool,
}

impl Candidate {
    /// `line` with this in place of what is typed at its end.
    pub fn taken(&self, line: &str) -> String {
        let kept = line.get(..self.from).unwrap_or(line);
        match self.quoted {
            true => format!("{kept}\"{}\"", self.text),
            false => format!("{kept}{}", self.text),
        }
    }

    fn of<E: FuzzyEntry>(from: usize, found: FuzzyResult<E>, action: Option<Action>) -> Self {
        Self {
            from,
            text: found.entry.key().to_string(),
            hits: found.hits,
            action,
            note: None,
            quoted: false,
        }
    }

    /// Put in quotes where `quote` says another parameter follows it:
    /// without them, what is typed after it would be part of it.
    fn quoted_if(mut self, quote: bool) -> Self {
        self.quoted = quote;
        self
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
            note: None,
            quoted: false,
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
/// fit it, or what fits the parameter of the action it names that is
/// typed, by its kind.
///
/// While what an action is done to is typed, the actions whose labels go
/// on as the line does come first: "remove f" may be on its way to
/// "remove folder".
pub fn fits(line: &str, names: Names) -> Fits {
    let (action, index, from, text) = match typing(line) {
        Typing::Action { from, text } => {
            let found = fuzzy::best(commands(), text);
            let action = |found: FuzzyResult<Action>| {
                let action = found.entry;
                Candidate::of(from, found, Some(action))
            };
            return Fits::These(found.into_iter().map(action).collect());
        }
        Typing::Argument {
            action,
            index,
            from,
            text,
        } => (action, index, from, text),
    };
    let mut before = going_on(line);
    let parameters = action.parameters();
    let Some(parameter) = parameters.get(index) else {
        return match before.is_empty() {
            true => Fits::Nothing,
            false => Fits::These(before),
        };
    };
    // a name is quoted where another parameter follows it
    let quote = index + 1 < parameters.len();
    let found = |names: Vec<String>| -> Vec<Candidate> {
        let found = fuzzy::best(names.into_iter().map(Name), text).into_iter();
        found
            .map(|found| Candidate::of(from, found, None).quoted_if(quote))
            .collect()
    };
    let after = match parameter.kind {
        Kind::Text if before.is_empty() => return Fits::Nothing,
        Kind::Text => vec![],
        Kind::LibraryVideo => {
            let query = text.to_string();
            return Fits::Library {
                before,
                from,
                query,
            };
        }
        Kind::Path => {
            let typed = text.to_string();
            return Fits::Folders {
                before,
                from,
                typed,
            };
        }
        Kind::PlaylistVideo => {
            let videos = names.playlist.iter().cloned();
            let found = fuzzy::best(videos, text).into_iter();
            found
                .map(|found| Candidate::of(from, found, None).quoted_if(quote))
                .collect()
        }
        Kind::LibraryFolder => found(names.folders.to_vec()),
        Kind::Theme => found(
            ThemeSelection::iter()
                .map(|theme| theme.to_string())
                .collect(),
        ),
        Kind::Timespan => found(
            Timespan::ALL
                .iter()
                .map(|span| span.label().into())
                .collect(),
        ),
        Kind::Position => positions(names.playlist, from, text),
    };
    before.extend(after);
    Fits::These(before)
}

/// The positions of `playlist`, counted from 1, that start as `typed`
/// does, each with the video at it.
fn positions(playlist: &Playlist, from: usize, typed: &str) -> Vec<Candidate> {
    let typed = typed.trim();
    let hits: Vec<usize> = (0..typed.chars().count()).collect();
    let at = |(index, video): (usize, &Video)| {
        let text = (index + 1).to_string();
        text.starts_with(typed).then(|| Candidate {
            from,
            text,
            hits: hits.clone(),
            action: None,
            note: Some(video.as_str().to_string()),
            quoted: false,
        })
    };
    playlist.iter().enumerate().filter_map(at).collect()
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
        note: None,
        quoted: false,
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

    /// The words of `rest`: nothing, if a quote is not closed.
    fn words(rest: &str) -> Option<Vec<String>> {
        let words = split(rest, 0);
        let closed = words.iter().all(|word| word.closed);
        closed.then(|| words.iter().map(|word| word.text.to_string()).collect())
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
                index: 0,
                from: 7,
                text: ""
            }
        );
        assert_eq!(
            typing("Remove  Harb"),
            Typing::Argument {
                action: Action::Remove,
                index: 0,
                from: 8,
                text: "Harb"
            }
        );
        assert_eq!(
            typing("remove folder /srv"),
            Typing::Argument {
                action: Action::RemoveLibraryFolder,
                index: 0,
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
            // a name with spaces is quoted where the position follows it
            let quoted = taken(&line, 0).contains('"');
            assert_eq!(quoted, action == Action::Move, "{line:?}");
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
            note: None,
            quoted: false,
        };
        assert_eq!(candidate.taken("play Harb"), format!("play {FIRST}"));
        // whatever is in its place since
        assert_eq!(
            candidate.taken(&format!("play {SECOND}")),
            format!("play {FIRST}")
        );
    }

    /// The line once the candidate `index` of what fits it is taken.
    fn taken(line: &str, index: usize) -> String {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        let Fits::These(these) = fits(line, names) else {
            panic!("nothing fits {line:?}");
        };
        let videos: Vec<&Candidate> = these.iter().filter(|c| c.action.is_none()).collect();
        videos[index].taken(line)
    }

    #[test]
    fn every_parameter_is_given_in_its_place() {
        let args = arguments;
        let strings = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        // the one name takes the words beyond, as they are typed
        assert_eq!(
            args(Action::SendMessage, "hello  big world"),
            Some(strings(&["hello  big world"]))
        );
        assert_eq!(
            args(Action::Move, &format!("{FIRST} 3")),
            Some(strings(&[FIRST, "3"]))
        );
        assert_eq!(
            args(Action::Move, &format!("\"{FIRST}\" 3")),
            Some(strings(&[FIRST, "3"]))
        );
        // without a number at its end, all of it is the video
        assert_eq!(args(Action::Move, FIRST), Some(strings(&[FIRST])));
        assert_eq!(
            args(Action::Play, &format!("\"{FIRST}\"")),
            Some(strings(&[FIRST]))
        );
        // a room and a password are two names: one with a space is quoted
        assert_eq!(
            args(Action::JoinRoom, r#""movie night" secret"#),
            Some(strings(&["movie night", "secret"]))
        );
        assert_eq!(args(Action::JoinRoom, "movie night secret"), None);
        assert_eq!(args(Action::JoinRoom, r#""movie night"#), None);
    }

    #[test]
    fn the_parameter_typed_is_the_one_the_line_has_reached() {
        fn index(line: &str) -> Option<usize> {
            match typing(line) {
                Typing::Argument { index, .. } => Some(index),
                Typing::Action { .. } => None,
            }
        }
        assert_eq!(index("move "), Some(0));
        // a name without quotes goes on over its spaces
        assert_eq!(index("move Harbour Li"), Some(0));
        assert_eq!(index(&format!("move \"{FIRST}\" ")), Some(1));
        assert_eq!(index(&format!("move \"{FIRST}\" 2")), Some(1));
        assert_eq!(index("join room matinee "), Some(1));
        assert_eq!(index("join room matinee secret "), Some(2), "beyond");
        assert_eq!(index("ready "), Some(0));
        assert_eq!(index("move"), None);
    }

    #[test]
    fn positions_are_offered_from_one_with_the_video_at_each() {
        let line = format!("move \"{FIRST}\" ");
        assert_eq!(offered(&line), ["1", "2", "3"]);
        assert_eq!(offered(&format!("{line}2")), ["2"]);
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        let Fits::These(these) = fits(&line, names) else {
            panic!("no positions");
        };
        assert_eq!(these[2].note.as_deref(), Some(ACCENTED));
        assert_eq!(these[2].taken(&line), format!("{line}3"));
    }

    #[test]
    fn a_signature_says_what_is_required_and_what_optional() {
        assert_eq!(
            signature(Action::Move),
            (
                "Move",
                vec!["<video>".to_string(), "[position]".to_string()]
            )
        );
        assert_eq!(
            signature(Action::JoinRoom),
            (
                "Join room",
                vec!["<room>".to_string(), "[password]".to_string()]
            )
        );
        assert_eq!(signature(Action::SetReady), ("Ready", vec![]));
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
