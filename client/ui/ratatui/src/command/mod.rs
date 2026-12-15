//! A line of the command line: the action it names, what that is done to,
//! and what fits what is typed so far.
//!
//! An action is typed by its short name, in any case, and what it is done
//! to follows the name (`client/ui/DESIGN.md` §7). Moving around is done
//! with keys and is not typed: a way of moving around has no name.

use niketsu_core::file_database::FileEntry;
use niketsu_core::fuzzy::{self, FuzzyEntry};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Action, FittingFolder, Kind, LineError, Parameter, Timespan};
use niketsu_core::util::FuzzyResult;
use strum::IntoEnumIterator;

use crate::theme::ThemeSelection;

mod run;
pub(crate) mod widget;

/// The name an action is typed by: short and one word, as a command of a
/// shell is. No name for a way of moving around, nor for the command line
/// itself. Like the names of keys in the keymap, these are the TUI's own;
/// what they do is said in core's words.
pub const fn name(action: Action) -> Option<&'static str> {
    let name = match action {
        Action::JoinRoom => "join",
        Action::SetReady => "ready",
        Action::SendMessage => "say",
        Action::ShareVideo => "share",
        Action::StopSharing => "unshare",
        Action::StreamFromUser => "stream",
        Action::Play => "play",
        Action::Remove => "rm",
        Action::Move => "mv",
        Action::AddToPlaylist => "add",
        Action::AddFromClipboard => "clip",
        Action::ExtendDown => "extend",
        Action::ExtendUp => "extendup",
        Action::SearchPlaylist => "find",
        Action::GoToPlaying => "playing",
        Action::GoToVideo => "goto",
        Action::UndoPlaylistChange => "undo",
        Action::RedoPlaylistChange => "redo",
        Action::OpenLibraryFolders => "folders",
        Action::AddLibraryFolder => "addfolder",
        Action::BrowseFolders => "browse",
        Action::RemoveLibraryFolder => "rmfolder",
        Action::RescanLibrary => "rescan",
        Action::StopScan => "stopscan",
        Action::SearchLibrary => "search",
        Action::ShowRecentlyAdded => "recent",
        Action::ChooseTimespan => "span",
        Action::OpenSavedPlaylists => "saved",
        Action::OpenSettings => "settings",
        Action::SetRelay => "relay",
        Action::SetPort => "port",
        Action::SetJoinOnStart => "joinonstart",
        Action::SetKeepSharing => "keepsharing",
        Action::ChooseTheme => "theme",
        Action::RestoreDefaults => "defaults",
        Action::OpenHelp => "help",
        Action::FilterHelp => "filter",
        Action::OpenMenu => "menu",
        Action::CopyVideos => "copy",
        Action::PasteVideos => "paste",
        Action::ReverseSelection => "reverse",
        Action::CopyName => "copyname",
        Action::ShowFullName => "fullname",
        Action::Quit => "quit",
        Action::OpenCommandLine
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
        | Action::EarlierLines => return None,
    };
    Some(name)
}

/// Every action that can be typed, in the order of [`Action::ALL`].
pub fn commands() -> impl Iterator<Item = Action> {
    Action::ALL
        .iter()
        .copied()
        .filter(|action| name(*action).is_some())
}

/// An action, searched for by its name.
#[derive(Debug, Clone, Copy)]
struct Command(Action);

impl FuzzyEntry for Command {
    fn key(&self) -> &str {
        name(self.0).unwrap_or_default()
    }
}

/// The command `line` starts with, and the byte its name ends at: the
/// first word, in any case.
fn named(line: &str) -> Option<(Action, usize)> {
    let start = line.len() - line.trim_start().len();
    let word = line[start..].split(char::is_whitespace).next()?;
    let action =
        commands().find(|action| name(*action).is_some_and(|n| n.eq_ignore_ascii_case(word)))?;
    Some((action, start + word.len()))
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
/// parameters that is typed, in their order, and not for those after.
/// The one parameter that is a name takes the words beyond what the
/// action takes, as they are typed, its spaces included: `mv Harbour
/// Lights - 01.mkv 3`. A position is not given when the last word is no
/// number. Words typed after an action that takes nothing are not looked
/// at.
pub fn arguments(action: Action, rest: &str) -> Result<Vec<String>, LineError> {
    let mut parameters = action.parameters();
    if parameters.is_empty() {
        return Ok(Vec::new());
    }
    let words = split(rest, 0);
    if words.iter().any(|word| !word.closed) {
        return Err(LineError::OpenQuote);
    }
    let numbered = words
        .last()
        .is_some_and(|word| word.text.parse::<usize>().is_ok());
    if let Some((last, before)) = parameters.split_last()
        && last.kind == Kind::Position
        && !numbered
    {
        parameters = before;
    }
    let text = |word: &Word| word.text.to_string();
    if words.len() <= parameters.len() {
        return Ok(words.iter().map(text).collect());
    }
    let name = the_name(parameters).ok_or(LineError::NotParted)?;
    let beyond = words.len() - parameters.len();
    let (first, last) = (words[name], words[name + beyond]);
    let named = rest[first.start..last.end].to_string();
    let before = words[..name].iter().map(text);
    let after = words[name + beyond + 1..].iter().map(text);
    Ok(before.chain([named]).chain(after).collect())
}

/// Why `values` is not what `action` needs: the first parameter it needs
/// that is not given.
pub fn needed(action: Action, values: &[String]) -> Result<(), LineError> {
    let parameters = action.parameters().iter().skip(values.len());
    match parameters.into_iter().find(|parameter| !parameter.optional) {
        Some(parameter) => Err(LineError::NotGiven(parameter.name)),
        None => Ok(()),
    }
}

/// `action` as it is typed, what it is done to written as a function's
/// parameters are: a required one in angle brackets, an optional one in
/// square brackets. The name first, then one entry for each parameter.
pub fn signature(action: Action) -> (&'static str, Vec<String>) {
    let parameter = |parameter: &Parameter| match parameter.optional {
        true => format!("[{}]", parameter.name),
        false => format!("<{}>", parameter.name),
    };
    let parameters = action.parameters().iter().map(parameter).collect();
    (name(action).unwrap_or(action.label()), parameters)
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
    /// The videos of the library that fit `query`, from byte `from` of the
    /// line on: the library is searched first.
    Library { from: usize, query: String },
    /// The folders the path `typed` may go on to, from byte `from` of the
    /// line on: they are looked for first.
    Folders { from: usize, typed: String },
    /// Nothing is offered: what is typed is the user's own.
    Nothing,
}

/// What fits what is typed at the end of `line`: the actions whose names
/// fit it, or what fits the parameter of the action it names that is
/// typed, by its kind.
pub fn fits(line: &str, names: Names) -> Fits {
    let (action, index, from, text) = match typing(line) {
        Typing::Action { from, text } => {
            let found = fuzzy::best(commands().map(Command), text);
            let action = |found: FuzzyResult<Command>| {
                let action = found.entry.0;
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
    let parameters = action.parameters();
    let Some(parameter) = parameters.get(index) else {
        return Fits::Nothing;
    };
    // a name is quoted where another parameter follows it
    let quote = index + 1 < parameters.len();
    let found = |names: Vec<String>| -> Vec<Candidate> {
        let found = fuzzy::best(names.into_iter().map(Name), text).into_iter();
        found
            .map(|found| Candidate::of(from, found, None).quoted_if(quote))
            .collect()
    };
    let fit = match parameter.kind {
        Kind::Text => return Fits::Nothing,
        Kind::LibraryVideo => {
            let query = text.to_string();
            return Fits::Library { from, query };
        }
        Kind::Path => {
            let typed = text.to_string();
            return Fits::Folders { from, typed };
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
    Fits::These(fit)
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
    use std::collections::HashSet;

    use niketsu_core::ui::Scope;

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

    fn fit(line: &str) -> Fits {
        let playlist = playlist();
        let folders = folders();
        let names = Names {
            playlist: &playlist,
            folders: &folders,
        };
        fits(line, names)
    }

    /// The texts of what fits `line`, the best first.
    fn offered(line: &str) -> Vec<String> {
        match fit(line) {
            Fits::These(these) => these.into_iter().map(|c| c.text).collect(),
            other => panic!("{line:?} offers {other:?}"),
        }
    }

    /// The line once the candidate `index` of what fits it is taken.
    fn taken(line: &str, index: usize) -> String {
        let Fits::These(these) = fit(line) else {
            panic!("nothing fits {line:?}");
        };
        these[index].taken(line)
    }

    /// The words of `rest`: nothing, if a quote is not closed.
    fn words(rest: &str) -> Option<Vec<String>> {
        let words = split(rest, 0);
        let closed = words.iter().all(|word| word.closed);
        closed.then(|| words.iter().map(|word| word.text.to_string()).collect())
    }

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_name_is_one_word_of_its_own() {
        let mut seen = HashSet::new();
        for action in commands() {
            let name = name(action).expect("a name");
            assert!(!name.contains(char::is_whitespace), "{name:?}");
            assert_eq!(name, name.to_lowercase(), "{name:?}");
            assert!(seen.insert(name), "{name:?} twice");
        }
        assert!(commands().all(|action| action.scope() != Scope::Movement));
        assert_eq!(name(Action::OpenCommandLine), None);
    }

    #[test]
    fn an_action_is_typed_by_its_name_in_any_case() {
        for action in commands() {
            let name = name(action).expect("a name");
            assert_eq!(typed(name), Some((action, "")), "{action:?}");
        }
        assert_eq!(typed("  RM  "), Some((Action::Remove, "")));
        assert_eq!(
            typed("rmfolder /srv"),
            Some((Action::RemoveLibraryFolder, "/srv"))
        );
        // a name is a word, not the start of one, and a label is none
        assert_eq!(typed("rmx"), None);
        assert_eq!(
            typed("rescan library"),
            Some((Action::RescanLibrary, "library"))
        );
        assert_eq!(typed("move"), None);
        assert_eq!(typed(""), None);
    }

    #[test]
    fn a_word_in_quotes_may_hold_spaces() {
        let words = |rest| words(rest).map(|words| words.join("|"));
        assert_eq!(words("matinee"), Some("matinee".into()));
        assert_eq!(words("  matinee   secret "), Some("matinee|secret".into()));
        assert_eq!(words(r#""movie night""#), Some("movie night".into()));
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
    fn every_parameter_is_given_in_its_place() {
        let args = |action, rest: &str| arguments(action, rest).ok();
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
            needed(Action::Move, &strings(&[FIRST])),
            Err(LineError::NotGiven("position"))
        );
        assert_eq!(needed(Action::Play, &[]), Err(LineError::NotGiven("video")));
        assert_eq!(needed(Action::JoinRoom, &[]), Ok(()));
        assert_eq!(arguments(Action::SetReady, "now"), Ok(vec![]));
        assert_eq!(
            args(Action::Play, &format!("\"{FIRST}\"")),
            Some(strings(&[FIRST]))
        );
        // a room and a password are two names: one with a space is quoted
        assert_eq!(
            args(Action::JoinRoom, r#""movie night" secret"#),
            Some(strings(&["movie night", "secret"]))
        );
        assert_eq!(
            arguments(Action::JoinRoom, "movie night secret"),
            Err(LineError::NotParted)
        );
        assert_eq!(
            arguments(Action::JoinRoom, r#""movie night"#),
            Err(LineError::OpenQuote)
        );
    }

    #[test]
    fn the_parameter_typed_is_the_one_the_line_has_reached() {
        fn at(line: &str) -> Option<(usize, usize, &str)> {
            match typing(line) {
                Typing::Argument {
                    index, from, text, ..
                } => Some((index, from, text)),
                Typing::Action { .. } => None,
            }
        }
        assert_eq!(at("mv"), None);
        assert_eq!(at("mv "), Some((0, 3, "")));
        // a name without quotes goes on over its spaces
        assert_eq!(at("mv Harbour Li"), Some((0, 3, "Harbour Li")));
        assert_eq!(at(&format!("mv \"{FIRST}\" ")).map(|a| a.0), Some(1));
        assert_eq!(at(&format!("mv \"{FIRST}\" 2")).map(|a| a.0), Some(1));
        assert_eq!(at("join matinee ").map(|a| a.0), Some(1));
        assert_eq!(at("join matinee secret ").map(|a| a.0), Some(2), "beyond");
        assert_eq!(at("  RM  Harb"), Some((0, 6, "Harb")));
    }

    #[test]
    fn with_nothing_typed_every_command_fits_in_its_order() {
        let all: Vec<String> = commands().filter_map(name).map(String::from).collect();
        assert_eq!(offered(""), all);
    }

    #[test]
    fn the_commands_that_fit_best_come_first() {
        assert_eq!(offered("resc")[0], "rescan");
        assert_eq!(offered("RM")[0], "rm");
        assert!(offered("rm").contains(&"rmfolder".to_string()));
        assert_eq!(offered("xyzzy"), Vec::<String>::new());
    }

    #[test]
    fn a_video_of_the_playlist_is_offered_for_what_is_done_to_one() {
        for command in ["play", "rm", "mv", "goto"] {
            let line = format!("{command} ");
            assert_eq!(offered(&line), [FIRST, SECOND, ACCENTED], "{line:?}");
            // quoted where the position follows it
            assert_eq!(taken(&line, 0).contains('"'), command == "mv", "{line:?}");
        }
        assert_eq!(offered("play kami"), [ACCENTED]);
        assert_eq!(taken("play kami", 0), format!("play {ACCENTED}"));
    }

    #[test]
    fn positions_are_offered_from_one_with_the_video_at_each() {
        let line = format!("mv \"{FIRST}\" ");
        assert_eq!(offered(&line), ["1", "2", "3"]);
        assert_eq!(offered(&format!("{line}2")), ["2"]);
        let Fits::These(these) = fit(&line) else {
            panic!("no positions");
        };
        assert_eq!(these[2].note.as_deref(), Some(ACCENTED));
        assert_eq!(these[2].taken(&line), format!("{line}3"));
    }

    #[test]
    fn folders_themes_and_time_spans_are_offered_by_their_names() {
        assert_eq!(offered("rmfolder "), folders());
        assert_eq!(offered("rmfolder alice"), ["/home/alice/Videos"]);
        assert_eq!(offered("theme gruvbox dark")[0], "Gruvbox Dark");
        assert_eq!(offered("span "), ["Past day", "Past week", "Past month"]);
        assert_eq!(offered("span week"), ["Past week"]);
    }

    #[test]
    fn what_is_the_users_own_is_offered_nothing() {
        for line in ["say hello", "join matinee", "port 7766", "rescan now"] {
            assert_eq!(fit(line), Fits::Nothing, "{line:?}");
        }
    }

    #[test]
    fn the_library_and_the_disk_are_searched_first() {
        assert_eq!(
            fit("add harb"),
            Fits::Library {
                from: 4,
                query: "harb".to_string()
            }
        );
        assert_eq!(
            fit("addfolder ~/Vid"),
            Fits::Folders {
                from: 10,
                typed: "~/Vid".to_string()
            }
        );
    }

    #[test]
    fn a_signature_says_what_is_required_and_what_optional() {
        assert_eq!(
            signature(Action::Move),
            ("mv", strings(&["<video>", "<position>"]))
        );
        assert_eq!(
            signature(Action::JoinRoom),
            ("join", strings(&["[room]", "[password]"]))
        );
        assert_eq!(signature(Action::SetReady), ("ready", vec![]));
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
