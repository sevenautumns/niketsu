//! Prints what core makes of the names of the videos in the folders it is
//! given: which show and episode each is, when the next one may come, and
//! what to watch next. It reads the names and the dates of files, not
//! niketsu's config, and writes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::FileType;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs, io};

use itertools::Itertools;
use niketsu_core::file_database::{FileEntry, FileStore, is_video};
use niketsu_core::playlist::Video;
use niketsu_core::watched::episode::{Kind, SPECIALS, parse};
use niketsu_core::watched::next::{estimate, up_next};

const USAGE: &str = r#"Usage: cargo run --release -p niketsu-core --example episodes -- <folder>... | less
To see what is next after an episode, add as often as wanted: --watched "Some Show S02E04""#;

#[derive(Default)]
struct Show {
    years: BTreeSet<u32>,
    /// When the first file of each episode of each season came.
    episodes: BTreeMap<(Option<u32>, u32), Option<SystemTime>>,
}

fn main() {
    let (mut files, mut watched) = (BTreeSet::new(), Vec::new());
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg == "--watched" {
            true => watched.extend(args.next().map(|name| name.to_string_lossy().into_owned())),
            false => walk(Path::new(&arg), &mut files),
        }
    }
    let text = match env::args_os().len() {
        0 | 1 => USAGE.to_string(),
        _ => report(files, &watched, SystemTime::now()),
    };
    // a pager that is left early is no error
    let _ = writeln!(io::stdout(), "{text}");
}

/// Finds what mpv plays below `folder`. Links are skipped, as in a library.
fn walk(folder: &Path, files: &mut BTreeSet<PathBuf>) {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => return eprintln!("{}: {error}", folder.display()),
    };
    for entry in entries.flatten() {
        let (path, kind) = (entry.path(), entry.file_type());
        // `of_file` takes audio too, but no name that is not UTF-8
        let plays = is_video(&path) || Video::of_file(&path).is_some();
        if kind.as_ref().is_ok_and(FileType::is_dir) {
            walk(&path, files);
        } else if kind.is_ok_and(|kind| kind.is_file()) && plays {
            files.insert(path);
        }
    }
}

fn report(files: BTreeSet<PathBuf>, watched: &[String], now: SystemTime) -> String {
    let (videos, audio): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| is_video(file));
    let videos = videos.into_iter().map(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let modified = path.metadata().and_then(|file| file.modified()).ok();
        FileEntry::new(name.into_owned(), path, modified)
    });
    let videos = videos.collect_vec();

    let mut shows: BTreeMap<String, Show> = BTreeMap::new();
    let (mut movies, mut numbers, mut unplaced) = (Vec::new(), Vec::new(), Vec::new());
    let mut episodes = 0;
    for file in &videos {
        let name = file.file_name();
        match parse(name) {
            Kind::Episode(it) => {
                episodes += 1;
                let show = shows.entry(it.show).or_default();
                show.years.extend(it.year);
                for episode in it.episodes {
                    let came = file.modified().copied();
                    let first = show.episodes.entry((it.season, episode)).or_insert(came);
                    *first = came.min(*first);
                }
            }
            Kind::Movie { title, year } => movies.push(format!("{title} ({year})")),
            // an episode, if only a show stood before it
            Kind::Unknown if parse(&format!("x - {name}")) != Kind::Unknown => {
                let mut folders = file.path().iter().rev().skip(1);
                let (season, show) = (folders.next(), folders.next());
                let folder = PathBuf::from_iter(show.into_iter().chain(season));
                numbers.push(format!("{name:<29} in {}", folder.display()));
            }
            Kind::Unknown => unplaced.push(name.to_string()),
        }
    }
    movies.sort();
    let names = videos.iter().map(|file| file.file_name());
    let head = format!(
        "{} videos: {episodes} episodes of {} shows, {} movies, {} not placed, \
         {} only a number\n\
         ({} audio files left out; {} names occur more than once)",
        videos.len(),
        shows.len(),
        movies.len(),
        unplaced.len(),
        numbers.len(),
        audio.len(),
        names.duplicates().count(),
    );

    let pairs = shows.keys().array_combinations();
    let pairs = pairs.filter(|pair| close(*pair));
    let pairs = pairs.map(|[one, other]| format!("{one}  |  {other}"));
    let rows = shows.iter().map(|(name, show)| row(name, show, now));
    let sections = [
        ("NOT PLACED", unplaced),
        ("ONLY A NUMBER, THE SHOW IS IN THE FOLDER", numbers),
        ("SHOWS WHOSE NAMES ARE CLOSE", pairs.collect()),
        ("SHOWS", rows.collect()),
        ("MOVIES", movies),
        ("NEXT, AS IF WATCHED A WEEK AGO", next(videos, watched, now)),
    ];
    let sections = sections.iter().map(|(title, rows)| {
        let rows = rows.iter().map(|row| format!("\n  {row}"));
        format!("\n\n{title} ({}){}", rows.len(), rows.format(""))
    });
    head + &sections.collect::<String>()
}

/// Whether two shows may be one: the same words but for one, or all the
/// same but for a letter or two in one place.
fn close([one, other]: [&String; 2]) -> bool {
    let words = |name: &str| name.split(' ').map(str::to_string).collect::<BTreeSet<_>>();
    let apart = words(one).symmetric_difference(&words(other)).count();
    let letters = |name: &str| name.chars().filter(|c| *c != ' ').collect_vec();
    let (one, other) = (letters(one), letters(other));
    let same = |(one, other): &(&char, &char)| one == other;
    let start = one.iter().zip(&other).take_while(same).count();
    let end = one
        .iter()
        .rev()
        .zip(other.iter().rev())
        .take_while(same)
        .count();
    let (short, long) = (one.len().min(other.len()), one.len().max(other.len()));
    apart <= 1 || long.saturating_sub(start + end) <= 2.min(short / 4)
}

/// `some show (2019)  S01 1-10, S02 1-4 6  weekly, next around Tue 22 Dec`
fn row(name: &str, show: &Show, now: SystemTime) -> String {
    let years = show.years.iter().map(|year| format!(" ({year})"));
    let name = name.to_string() + &years.collect::<String>();
    let seasons = show.episodes.keys().chunk_by(|(season, _)| *season);
    let seasons = seasons.into_iter().map(|(season, episodes)| {
        let runs = episodes.map(|(_, episode)| (*episode, *episode));
        let runs = runs.coalesce(|(first, last), next| match next.0 == last + 1 {
            true => Ok((first, next.1)),
            false => Err(((first, last), next)),
        });
        let season = season.map(|season| format!("S{season:02}"));
        let runs = runs.map(|(first, last)| match first == last {
            true => first.to_string(),
            false => format!("{first}-{last}"),
        });
        season.into_iter().chain(runs).join(" ")
    });
    let seasons = seasons.collect_vec().join(", ");
    let in_order = show
        .episodes
        .iter()
        .filter(|((season, _), _)| *season != Some(SPECIALS));
    let next = match estimate(&in_order.filter_map(|(_, came)| *came).collect_vec(), now) {
        Ok(next) => format!(
            "{}, next around {}",
            next.cadence,
            next.day.format("%a %-d %b")
        ),
        Err(why) => format!("no estimate: {why}"),
    };
    format!("{name:<29} {seasons:<24}  {next}")
}

fn next(videos: Vec<FileEntry>, watched: &[String], now: SystemTime) -> Vec<String> {
    let a_week_ago = now - Duration::from_secs(7 * 24 * 60 * 60);
    let history = watched
        .iter()
        .map(|name| (format!("{name}.mkv").into(), a_week_ago));
    let next = up_next(&FileStore::from_iter(videos), &history.collect_vec(), now);
    let rows = next.iter().map(|next| {
        let new = if next.new { ", new" } else { "" };
        let gap = if next.after_gap { ", after a gap" } else { "" };
        format!("{:<29} {}{new}{gap}", next.show, next.video.as_str())
    });
    rows.collect()
}
