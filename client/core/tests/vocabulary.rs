//! The words a user reads come from one vocabulary, `client/ui/DESIGN.md` §4.
//! This test takes the "Never say" column of that table and fails on a
//! string literal under `client/` that says one of its words.
//!
//! Not every literal is read by a user. Tests, examples, build scripts and
//! the player are left out ([`NOT_SHOWN_PATHS`]), and so are attributes and
//! what goes to the log or into an error ([`NOT_SHOWN_MACROS`],
//! [`NOT_SHOWN_CALLS`]).
//!
//! [`ALLOWED`] holds the offenders of the day this test was written. It only
//! shrinks: the test also fails on an entry a file no longer needs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// What each file under `client/` still says of the "Never say" column.
const ALLOWED: &[(&str, &[&str])] = &[
    ("core/src/communicator/chat.rs", &["connect", "select"]),
    ("core/src/file_database/mod.rs", &["update"]),
    (
        "core/src/ui.rs",
        &[
            "database",
            "file",
            "file database",
            "load",
            "provide",
            "request",
        ],
    ),
    ("core/src/video_provider.rs", &["file"]),
    ("ui/iced/src/main_window/mod.rs", &["request"]),
    (
        "ui/iced/src/widget/database/mod.rs",
        &["database", "file", "file database", "files", "update"],
    ),
    ("ui/iced/src/widget/file_search/mod.rs", &["file", "files"]),
    (
        "ui/iced/src/widget/settings/mod.rs",
        &["auto connect", "connect", "directories"],
    ),
    (
        "ui/ratatui/src/view.rs",
        &["database", "database search", "delete", "load", "update"],
    ),
    (
        "ui/ratatui/src/widget/database/mod.rs",
        &["database", "file", "files", "load"],
    ),
    (
        "ui/ratatui/src/widget/footer/mod.rs",
        &["delete", "options", "select"],
    ),
    (
        "ui/ratatui/src/widget/help/mod.rs",
        &[
            "connect",
            "database",
            "delete",
            "file",
            "files",
            "load",
            "login",
            "media paths",
            "options",
            "path",
            "push",
            "select",
        ],
    ),
    ("ui/ratatui/src/widget/login/mod.rs", &["login"]),
    (
        "ui/ratatui/src/widget/media/mod.rs",
        &["directories", "path"],
    ),
    (
        "ui/ratatui/src/widget/options/mod.rs",
        &[
            "db",
            "file",
            "file request",
            "login",
            "media paths",
            "options",
            "path",
            "request",
            "toggle file share",
            "update",
        ],
    ),
    ("ui/ratatui/src/widget/playlist_browser/mod.rs", &["path"]),
    (
        "ui/ratatui/src/widget/settings/mod.rs",
        &["auto connect", "auto share", "connect"],
    ),
];

/// Macros whose text goes to the log, into an error or into a panic.
const NOT_SHOWN_MACROS: &[&str] = &[
    "trace",
    "debug",
    "info",
    "warn",
    "error",
    "log_err",
    "log_err_msg",
    "bail",
    "anyhow",
    "ensure",
    "panic",
    "unreachable",
    "unimplemented",
    "todo",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
];

/// Calls whose text goes into an error, a panic or a `Debug` output.
const NOT_SHOWN_CALLS: &[&str] = &[
    "Err",
    "context",
    "with_context",
    "expect",
    "debug_struct",
    "debug_tuple",
    "field",
];

/// Folders and files that hold no text a user reads. The player crate names
/// mpv's properties and events, and shows nothing itself.
const NOT_SHOWN_PATHS: &[&str] = &[
    "target", "mpv", "tests", "tests.rs", "examples", "benches", "build.rs",
];

/// A string literal and the line it starts on.
struct Literal {
    line: usize,
    text: String,
}

/// An open bracket: whether what it holds is shown to a user, and where it
/// starts if it opens an attribute.
struct Open {
    shown: bool,
    attribute: Option<usize>,
}

/// The string literals of `source` a user may read.
fn literals(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let at = |index: usize| chars.get(index).copied().unwrap_or('\0');
    // how many `#` the raw string starting at `index` is fenced with
    let raw_string = |index: usize| {
        let hashes = (index + 1..).take_while(|&j| at(j) == '#').count();
        (at(index + 1 + hashes) == '"').then_some(hashes)
    };
    let mut found = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    // the identifier this position follows, and whether a `!` follows it
    let mut ident = String::new();
    let mut bang = false;
    // whether this position follows the `#` of an attribute
    let mut hash = false;
    // whether this position follows `#[cfg(test)]`, up to the item's body
    let mut test_item = false;
    let mut line = 1;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let shown = open.last().is_none_or(|open| open.shown);
        match c {
            '\n' => line += 1,
            c if c.is_whitespace() => {}
            '/' if at(i + 1) == '/' => {
                while at(i + 1) != '\n' && i + 1 < chars.len() {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                let mut depth = 0;
                loop {
                    match (at(i), at(i + 1)) {
                        ('/', '*') => depth += 1,
                        ('*', '/') => depth -= 1,
                        ('\n', _) => line += 1,
                        _ => {}
                    }
                    if depth == 0 || i + 1 >= chars.len() {
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            '"' => {
                let start = line;
                let mut text = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    if at(i) == '\n' {
                        line += 1;
                    }
                    text.push(at(i));
                    i += 1;
                }
                if shown {
                    found.push(Literal { line: start, text });
                }
                ident.clear();
            }
            'r' if raw_string(i).is_some() => {
                let hashes = raw_string(i).unwrap_or_default();
                let closes = |from: usize| {
                    at(from) == '"' && (1..=hashes).all(|hash| at(from + hash) == '#')
                };
                let start = line;
                let mut text = String::new();
                i += hashes + 2;
                while i < chars.len() && !closes(i) {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
                i += hashes;
                if shown {
                    found.push(Literal { line: start, text });
                }
                ident.clear();
            }
            '\'' => {
                // a character, unless it is a lifetime
                if at(i + 1) == '\\' {
                    i += 2;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                } else if at(i + 2) == '\'' {
                    i += 2;
                }
                ident.clear();
            }
            c if c.is_alphanumeric() || c == '_' => {
                ident.clear();
                while at(i).is_alphanumeric() || at(i) == '_' {
                    ident.push(at(i));
                    i += 1;
                }
                bang = false;
                hash = false;
                continue;
            }
            '!' if at(i + 1) != '=' => bang = !ident.is_empty(),
            '#' => hash = true,
            '(' | '[' | '{' => {
                let not_shown = match bang {
                    true => NOT_SHOWN_MACROS.contains(&ident.as_str()),
                    false => c == '(' && NOT_SHOWN_CALLS.contains(&ident.as_str()),
                };
                let attribute = (c == '[' && hash).then_some(i);
                let test_body = c == '{' && test_item;
                if test_body {
                    test_item = false;
                }
                open.push(Open {
                    shown: shown && !not_shown && attribute.is_none() && !test_body,
                    attribute,
                });
                ident.clear();
                bang = false;
                hash = false;
            }
            ')' | ']' | '}' => {
                if let Some(start) = open.pop().and_then(|open| open.attribute) {
                    let attribute: String = chars[start + 1..i].iter().collect();
                    test_item = attribute == "cfg(test)";
                }
                ident.clear();
                bang = false;
            }
            ';' => {
                test_item = false;
                ident.clear();
                bang = false;
            }
            _ => {
                ident.clear();
                bang = false;
                hash = false;
            }
        }
        i += 1;
    }
    found
}

/// The words of `text`, in lower case.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Whether `said` is `word` or a form of it: "connected" is "connect".
fn is_form_of(said: &str, word: &str) -> bool {
    let Some(ending) = said.strip_prefix(word) else {
        let stem = &word[..word.len() - 1];
        return (word.ends_with('e') && said.strip_prefix(stem) == Some("ing"))
            || (word.ends_with('y') && said.strip_prefix(stem) == Some("ies"));
    };
    matches!(ending, "" | "s" | "es" | "d" | "ed" | "ing")
}

/// The entries of the "Never say" column of the vocabulary, each as its
/// words.
fn never_say(design: &str) -> Vec<Vec<String>> {
    let vocabulary = design
        .split("\n## ")
        .find(|section| section.starts_with("4. Vocabulary"))
        .expect("DESIGN.md has a section 4, Vocabulary");
    let rows = vocabulary.lines().filter(|line| line.starts_with('|'));
    let entries: Vec<Vec<String>> = rows
        // the head of the table and its rule
        .skip(2)
        .filter_map(|row| row.split('|').nth(2))
        .flat_map(|cell| cell.split(','))
        .map(words)
        .filter(|entry| !entry.is_empty())
        .collect();
    assert!(!entries.is_empty(), "the vocabulary has a Never say column");
    entries
}

/// What a user reads of the literal `text`: nothing of a name in snake
/// case, which is a name in code, and nothing of what a format string
/// holds in braces, which names a value.
fn shown(text: &str) -> String {
    let is_name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    if text.contains('_') && text.chars().all(is_name) {
        return String::new();
    }
    let mut shown = String::new();
    let mut braces = 0usize;
    for c in text.chars() {
        match c {
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            c if braces == 0 => shown.push(c),
            _ => shown.push(' '),
        }
    }
    shown
}

/// The entries of `never_say` that the literal `text` says.
fn said<'a>(text: &str, never_say: &'a [Vec<String>]) -> Vec<&'a [String]> {
    let text = words(&shown(text));
    never_say
        .iter()
        .filter(|entry| {
            text.windows(entry.len()).any(|window| {
                window
                    .iter()
                    .zip(entry.iter())
                    .all(|(said, word)| is_form_of(said, word))
            })
        })
        .map(Vec::as_slice)
        .collect()
}

/// The Rust files under `folder` that may hold text a user reads.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("reading {}: {error}", folder.display()))
        .map(|entry| entry.expect("an entry of the folder").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_none_or(|name| NOT_SHOWN_PATHS.contains(&name)) {
            continue;
        }
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_text_says_what_the_vocabulary_never_says() {
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let design = fs::read_to_string(client.join("ui/DESIGN.md")).expect("client/ui/DESIGN.md");
    let never_say = never_say(&design);

    let mut files = Vec::new();
    sources(&client, &mut files);

    let allowed: BTreeMap<&str, BTreeSet<&str>> = ALLOWED
        .iter()
        .map(|(file, entries)| (*file, entries.iter().copied().collect()))
        .collect();
    let mut failures = String::new();
    let mut seen = BTreeSet::new();

    for path in files {
        let file = path
            .strip_prefix(&client)
            .expect("a file under client/")
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(&path).expect("a source file");
        let allowed = allowed.get(file.as_str()).cloned().unwrap_or_default();
        seen.insert(file.clone());

        let mut says = BTreeSet::new();
        for literal in literals(&source) {
            for entry in said(&literal.text, &never_say) {
                let entry = entry.join(" ");
                if !allowed.contains(entry.as_str()) {
                    let Literal { line, text } = &literal;
                    writeln!(failures, "{file}:{line} says \"{entry}\": {text:?}").unwrap();
                }
                says.insert(entry);
            }
        }
        for entry in allowed.iter().filter(|entry| !says.contains(**entry)) {
            writeln!(
                failures,
                "{file} no longer says \"{entry}\": take it off ALLOWED"
            )
            .unwrap();
        }
    }
    for (file, _) in ALLOWED.iter().filter(|(file, _)| !seen.contains(*file)) {
        writeln!(failures, "{file} is not a file: take it off ALLOWED").unwrap();
    }

    assert!(
        failures.is_empty(),
        "words of the \"Never say\" column of client/ui/DESIGN.md §4:\n{failures}"
    );
}

#[test]
fn literals_are_found_where_a_user_reads_them() {
    let source = r##"
        // "a comment"
        /* "a block /* nested */ comment" */
        #[strum(serialize = "an attribute")]
        fn shown<'a>(name: &'a str) -> String {
            warn!(?name, "a log line");
            let quote = '"';
            let raw = r#"a "raw" one"#;
            bail!("an error {}", format!("inside it"));
            file.read().context("an error's context")?;
            let Some(line) = lines.next() else {
                return debug!("another log line");
            };
            PlayerMessage::error("an error line");
            format!("shown {name}\" still shown")
        }

        #[cfg(test)]
        mod tests {
            const TEXT: &str = "a test";
        }
    "##;
    let found: Vec<String> = literals(source)
        .into_iter()
        .map(|literal| literal.text)
        .collect();
    assert_eq!(
        found,
        [
            "a \"raw\" one",
            "an error line",
            "shown {name}\" still shown"
        ]
    );
}

#[test]
fn a_form_of_a_word_is_that_word() {
    let never_say = [words("connect"), words("file database"), words("entry")];
    let says = |text: &str| !said(text, &never_say).is_empty();
    assert!(says("connected to the room"));
    assert!(says("Connecting"));
    assert!(says("Start file database update"));
    assert!(says("3 entries"));
    assert!(says("{len} entries"));
    assert!(!says("{entries}/{connect}"));
    assert!(!says("entry_query"));
    assert!(!says("a connection"));
    assert!(!says("database of files"));
    assert!(!says("sentry"));
}
