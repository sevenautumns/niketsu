use std::cmp::Reverse;
use std::time::SystemTime;

use arcstr::ArcStr;
use chrono::{DateTime, Local, NaiveDate, TimeDelta};
use itertools::Itertools;

use super::episode::{Kind, SPECIALS, parse};
use crate::file_database::{FileEntry, FileStore};
use crate::playlist::Video;
use crate::ui::LISTED_AT_MOST;

/// The episode of a show to watch next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    pub show: String,
    pub video: Video,
    /// Whether it came into the library after the show was last watched.
    pub new: bool,
    /// Whether episodes between it and the last one watched are missing.
    pub after_gap: bool,
}

/// A season and an episode: where a show stands.
type Place = (u32, u32);

/// The show the file called `name` is of, and the first and the last
/// episode it holds. An episode without a season is of the first one, so
/// that both ways to number a show compare. Nothing for a special.
fn place(name: &str) -> Option<(String, (Place, Place))> {
    let Kind::Episode(it) = parse(name) else {
        return None;
    };
    let season = it.season.unwrap_or(1);
    let (first, last) = it.episodes.into_inner();
    (season != SPECIALS).then_some((it.show, ((season, first), (season, last))))
}

/// Whether no episode is missing between `watched` and `next`. A season may
/// count on from the one before it.
fn follows(watched: Place, next: Place) -> bool {
    let ((season, episode), later) = (watched, watched.0 + 1);
    let starts = [(later, 0), (later, 1), (later, episode + 1)];
    next <= (season, episode + 1) || starts.contains(&next)
}

/// What to watch next of every show in `history`, which holds the names of
/// what was watched and when: the first episode in `library` after the last
/// one watched. Those that are new come first, then the shows watched last.
pub fn up_next(
    library: &FileStore,
    history: &[(ArcStr, SystemTime)],
    now: SystemTime,
) -> Vec<Next> {
    let watched = history.iter().filter_map(|(name, when)| {
        let (show, (_, last)) = place(name)?;
        Some((show, (last, *when)))
    });
    // how far each show was watched, and when last
    let watched = watched
        .into_grouping_map()
        .reduce(|(last, when), _, (other, at)| (last.max(other), when.max(at)));

    let ahead = library.iter().filter_map(|file| {
        let (show, (first, last)) = place(file.file_name())?;
        let (seen, _) = watched.get(&show)?;
        (last > *seen).then_some((show, (first, file)))
    });
    // of two files of one episode, the one that came first
    let came = |file: &FileEntry| file.modified().copied();
    let nearest = ahead
        .into_grouping_map()
        .min_by_key(|_, (first, file)| (*first, came(file)));

    let next = nearest.into_iter().map(|(show, (first, file))| {
        let (seen, when) = watched[&show];
        let next = Next {
            video: Video::from(&file.file_name_arc()),
            new: came(file).is_some_and(|came| when < came && came <= now),
            after_gap: !follows(seen, first),
            show,
        };
        (when, next)
    });
    next.sorted_by_cached_key(|(when, next)| (!next.new, Reverse(*when), next.show.clone()))
        .map(|(_, next)| next)
        .take(LISTED_AT_MOST)
        .collect()
}

// The limits of the estimate, in days and gaps between two days on which
// episodes came.

/// What came less than this apart came at once: a season taken whole.
const BATCH: i64 = 1;
/// Fewer gaps than this tell nothing.
const FEWEST_GAPS: usize = 3;
/// A show is regular if half of its gaps are off by less than one part in
/// this many.
const REGULAR: i64 = 4;
/// A gap of more than this many usual ones is a break, and only what came
/// after the last break counts.
const BREAK: i64 = 3;
/// After this many usual gaps without an episode none is expected.
const OVERDUE: i64 = 2;
/// How often a show may come, in days. Any other gap is irregular.
const CADENCES: [(i64, &str); 4] = [
    (1, "daily"),
    (7, "weekly"),
    (14, "every two weeks"),
    (30, "monthly"),
];

/// When the next episode of a show may come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estimate {
    /// How often one came, in words.
    pub cadence: &'static str,
    pub day: NaiveDate,
}

/// When the next episode of a show may come, going by when those that are
/// there came, each counted once; or in words why that is not to be told.
/// It carries on whatever delay the files of this user had.
pub fn estimate(arrivals: &[SystemTime], now: SystemTime) -> Result<Estimate, &'static str> {
    const TOO_FEW: &str = "too few to tell";
    let day = |time: SystemTime| DateTime::<Local>::from(time).date_naive();
    let came = arrivals.iter().filter(|came| **came <= now);
    let mut days = came.map(|came| day(*came)).sorted().collect_vec();
    days.dedup_by(|later, day| (*later - *day).num_days() < BATCH);
    let last = match days[..] {
        [] => return Err(TOO_FEW),
        [_] if arrivals.len() > 1 => return Err("all came within a day"),
        [.., last] => last,
    };

    let gaps = days.iter().tuple_windows();
    let gaps = gaps.map(|(day, next)| (*next - *day).num_days());
    let gaps = gaps.collect_vec();
    let usual = median(&gaps);
    let mut runs = gaps.rsplit(|gap| *gap > BREAK * usual);
    let run = runs.next().unwrap_or_default();
    if run.len() < FEWEST_GAPS {
        return Err(TOO_FEW);
    }
    let usual = median(run);
    let off = median(&run.iter().map(|gap| (gap - usual).abs()).collect_vec());
    let close = |off: i64, to: i64| off * REGULAR < to;
    let named = |days: i64| close(off, usual) && close((usual - days).abs(), days);
    let cadence = CADENCES.iter().find(|(days, _)| named(*days));
    let (days, cadence) = *cadence.ok_or("irregular")?;
    if (day(now) - last).num_days() > OVERDUE * days {
        return Err("overdue or on a break");
    }
    let day = last + TimeDelta::days(days);
    Ok(Estimate { cadence, day })
}

/// The middle one of `numbers`, of an even count the larger.
fn median(numbers: &[i64]) -> i64 {
    let mut sorted = numbers.iter().sorted();
    sorted.nth(numbers.len() / 2).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    const START: NaiveDate = NaiveDate::from_ymd_opt(2026, 2, 3).expect("a day");

    /// Noon of the day `days` after [`START`].
    fn noon(days: i64) -> SystemTime {
        let noon = (START + TimeDelta::days(days)).and_hms_opt(12, 0, 0);
        let noon = Local.from_local_datetime(&noon.expect("a time"));
        noon.single().expect("a time that exists once").into()
    }

    const WATCHED: i64 = 10;
    const BEFORE: i64 = 1;
    const SINCE: i64 = 11;

    /// What is next in a library of `files`, each with the day it came,
    /// once `watched` was [`WATCHED`]. All without their ending.
    fn after(watched: &[&str], files: &[(&str, i64)]) -> String {
        let history = watched.iter().map(|name| format!("{name}.mkv").into());
        let history = history.map(|name| (name, noon(WATCHED))).collect_vec();
        let library = files.iter().map(|(name, came)| {
            let name = format!("{name}.mkv");
            FileEntry::new(name.clone(), name.into(), Some(noon(*came)))
        });
        let next = up_next(&library.collect(), &history, noon(20));
        let said = next.iter().map(|next| {
            let new = if next.new { ", new" } else { "" };
            let gap = if next.after_gap { ", after a gap" } else { "" };
            next.video.as_str().replace(".mkv", "") + new + gap
        });
        said.collect_vec().join("; ")
    }

    #[test]
    fn the_first_episode_after_the_last_one_watched_is_next() {
        let files = [
            ("Show S01E01", BEFORE),
            ("Show S01E03", BEFORE),
            ("Show S01E04", SINCE),
        ];
        assert_eq!(
            after(&["Show S01E02", "Show S01E01"], &files),
            "Show S01E03"
        );

        let next = |watched, file| after(&[watched], &[(file, BEFORE)]);
        // the next season, also one that counts on from the first
        assert_eq!(next("Show S01E10", "Show S02E01"), "Show S02E01");
        assert_eq!(next("Show - 12", "Show S02E13"), "Show S02E13");
        assert_eq!(
            next("Show S01E05", "Show S01E07"),
            "Show S01E07, after a gap"
        );
        assert_eq!(
            next("Show S01E05", "Show S02E02"),
            "Show S02E02, after a gap"
        );
        // specials, recaps and the second of two in one file never are
        assert_eq!(next("Show S01E05", "Show S00E06"), "");
        assert_eq!(next("Show - 12", "Show - 12.5"), "");
        assert_eq!(next("Show S01E01E02", "Show S01E02"), "");
    }

    #[test]
    fn two_files_of_one_episode_are_one() {
        let files = [
            ("[B] Show - 02", SINCE),
            ("[A] Show - 03", SINCE),
            ("[B] Show - 03", BEFORE),
        ];
        // not the other file of what was watched, and not new because a
        // second file of it is
        assert_eq!(after(&["[A] Show - 02"], &files), "[B] Show - 03");
    }

    #[test]
    fn what_came_since_is_new_and_comes_first() {
        let files = [
            ("A Show - 02", BEFORE),
            ("B Show - 02", SINCE),
            ("C Show - 02", SINCE),
        ];
        let next = after(&["A Show - 01", "C Show - 01"], &files);
        assert_eq!(next, "C Show - 02, new; A Show - 02");
    }

    #[test]
    fn a_day_is_estimated_for_a_regular_show_alone() {
        let told = |came: &[i64], now| {
            let arrivals = came.iter().map(|day| noon(*day)).collect_vec();
            match estimate(&arrivals, noon(now)) {
                Ok(told) => format!("{}, {}", told.cadence, (told.day - START).num_days()),
                Err(why) => why.to_string(),
            }
        };
        assert_eq!(told(&[0, 7, 14, 21], 22), "weekly, 28");
        assert_eq!(
            told(&[0, 7, 15, 21, 28], 29),
            "weekly, 35",
            "one a day late"
        );
        assert_eq!(told(&[0, 1, 2, 3], 3), "daily, 4");
        assert_eq!(
            told(&[0, 0, 0, 0, 0, 7, 14, 21], 22),
            "weekly, 28",
            "a batch first"
        );
        assert_eq!(told(&[0, 0, 0, 0, 0], 22), "all came within a day");
        assert_eq!(told(&[0, 7, 14], 15), "too few to tell");
        assert_eq!(told(&[0, 3, 14, 19, 40], 41), "irregular");
        // a break is no part of it, and what came before it does not count
        assert_eq!(told(&[0, 1, 2, 3, 90, 97, 104, 111], 112), "weekly, 118");
        assert_eq!(told(&[0, 7, 14, 21, 90, 97], 98), "too few to tell");
        // it may be late, but not for ever
        assert_eq!(told(&[0, 7, 14, 21], 35), "weekly, 28");
        assert_eq!(told(&[0, 7, 14, 21], 36), "overdue or on a break");
    }
}
