use std::ops::RangeInclusive;
use std::path::Path;

use itertools::Itertools;

use crate::file_database::is_video;

/// What a file is, going by its name. The table in the tests below says
/// which names are understood, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Episode(Episode),
    Movie {
        title: String,
        year: u32,
    },
    /// Neither, or not to be told: a URL and audio, too.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    /// The words of the title in lower case: what the episodes of one show
    /// have in common, however their files are written.
    pub show: String,
    /// The year after the title, which is not part of `show`.
    pub year: Option<u32>,
    /// None if the name has none, as where the episodes of a show are
    /// numbered through. [`SPECIALS`] for what is outside the order.
    pub season: Option<u32>,
    /// Several if the file holds several.
    pub episodes: RangeInclusive<u32>,
}

/// The season that holds what no one has to watch to go on: `S00E05`, and
/// the recap `12.5`.
pub const SPECIALS: u32 = 0;

/// The numbers read as a year, where they follow a title. Not `2049`.
const YEARS: RangeInclusive<u32> = 1900..=2039;

/// A run of letters and digits, and what is between it and the one before.
struct Word<'a> {
    gap: &'a str,
    text: &'a str,
}

/// Where a name says which episode it is: the index of the word its title
/// ends before, the season, the episodes.
type Mark = (usize, Option<u32>, RangeInclusive<u32>);

/// What the file called `name` is.
pub fn parse(name: &str) -> Kind {
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    let Some(stem) = stem.filter(|_| is_video(path) && !name.contains("://")) else {
        return Kind::Unknown;
    };
    let text = outside_brackets(stem);
    let words = words(&text);
    // the last one: a title may hold another
    let year_at = words.iter().rposition(|word| year(word).is_some());
    // a movie can have a number, but hardly a season: `Show - 3 (1999)`
    let of_show = |(at, ..): &Mark| year_at.is_none_or(|year| year < *at);
    let mark = season_mark(&words).or_else(|| number_mark(&words).filter(of_show));

    if let Some((at, season, episodes)) = mark {
        let (title, named) = split_season(&words[..at]);
        let (title, year) = split_year(title);
        let (show, season) = (key(title), season.or(named));
        if !show.is_empty() {
            return Kind::Episode(Episode {
                show,
                year,
                season,
                episodes,
            });
        }
    } else if let Some(at) = year_at
        && let (title, Some(year)) = split_year(&words[..=at])
    {
        let title = key(title);
        return Kind::Movie { title, year };
    }
    Kind::Unknown
}

/// `stem` in lower case without what stands in `[]` and `{}`: the group,
/// the size, a checksum. Without apostrophes too: many names leave them out.
fn outside_brackets(stem: &str) -> String {
    let text = stem.to_lowercase().replace(['\'', '’'], "");
    let parts = text.split(['[', '{']);
    parts
        .filter_map(|part| part.rsplit([']', '}']).next())
        .join(" ")
}

fn words(mut text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    while let Some(start) = text.find(char::is_alphanumeric) {
        let (gap, rest) = text.split_at(start);
        let end = rest.find(|c: char| !c.is_alphanumeric());
        let (word, rest) = rest.split_at(end.unwrap_or(rest.len()));
        words.push(Word { gap, text: word });
        text = rest;
    }
    words
}

fn key(title: &[Word]) -> String {
    title.iter().map(|word| word.text).join(" ")
}

/// The number `text` starts with, and what follows it. One above 9999
/// counts nothing a person watches.
fn number(text: &str) -> Option<(u32, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit());
    let (digits, rest) = text.split_at(end.unwrap_or(text.len()));
    let number = digits.parse().ok().filter(|number| *number < 10_000)?;
    Some((number, rest))
}

fn year(word: &Word) -> Option<u32> {
    word.text.parse().ok().filter(|year| YEARS.contains(year))
}

/// A title and the year it ends in. A year alone is a title: `1923`.
fn split_year<'a, 'b>(title: &'a [Word<'b>]) -> (&'a [Word<'b>], Option<u32>) {
    match title {
        [show @ .., last] if !show.is_empty() && year(last).is_some() => (show, year(last)),
        _ => (title, None),
    }
}

/// A title and the season it ends in: `Show S2 - 05`, `Show Season 2 - 05`.
fn split_season<'a, 'b>(title: &'a [Word<'b>]) -> (&'a [Word<'b>], Option<u32>) {
    let (show, season) = match title {
        [show @ .., word, season] if word.text == "season" => (show, season.text),
        [show @ .., last] => (show, last.text.strip_prefix('s').unwrap_or_default()),
        [] => (title, ""),
    };
    match number(season) {
        Some((season, "")) => (show, Some(season)),
        _ => (title, None),
    }
}

/// `S01E02`, `S01 E02`, `1x02`: a season and an episode.
fn season_mark(words: &[Word]) -> Option<Mark> {
    words.iter().enumerate().find_map(|(at, word)| {
        let of_season = word.text.starts_with('s');
        let next = words.get(at + 1);
        let episode = next.filter(|next| of_season && next.text.starts_with('e'));
        let text = word.text.to_string() + episode.map_or("", |episode| episode.text);
        let (season, rest) = number(text.strip_prefix('s').unwrap_or(&text))?;
        let (first, rest) = number(rest.strip_prefix(if of_season { 'e' } else { 'x' })?)?;
        // not `1920x1080`
        let counts = of_season || season < 100;
        counts.then(|| (at, Some(season), first..=last(first, rest, next)))
    })
}

/// `Show - 12`, `Show Episode 12`, `Show E12`: an episode alone.
fn number_mark(words: &[Word]) -> Option<Mark> {
    words.iter().enumerate().find_map(|(at, word)| {
        let led = at > 0 && ["episode", "ep"].contains(&words[at - 1].text);
        let mut leads = ["episode", "ep", "e"].iter();
        let stuck = leads.find_map(|lead| word.text.strip_prefix(lead));
        // not `9-1-1`
        let dashed = word.gap.contains(['-', '–']) && word.gap.chars().count() > 1;
        let (first, rest) = number(stuck.unwrap_or(word.text))?;
        let counts = rest.is_empty() || rest.starts_with('v');
        if !(led || dashed || stuck.is_some()) || !counts || year(word).is_some() {
            return None;
        }
        let next = words.get(at + 1);
        let recap = next.is_some_and(|next| next.gap == "." && next.text == "5");
        let (at, season) = (at - usize::from(led), recap.then_some(SPECIALS));
        Some((at, season, first..=last(first, rest, next)))
    })
}

/// The last episode of a file that starts with `first`, from what follows
/// that: `E01E02`, `E01-E02`, `01-02`. A range of a hundred is none.
fn last(first: u32, rest: &str, next: Option<&Word>) -> u32 {
    let next = next.filter(|next| next.gap == "-");
    let follows = [rest, next.map_or("", |next| next.text)];
    let last = |text: &str| text.rsplit('e').next()?.parse().ok();
    let last = follows.into_iter().find_map(last);
    last.filter(|last| (first..first + 100).contains(last))
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kind` in short: `title S1 E2-3`, `title (2017)`.
    fn said(kind: Kind) -> String {
        let in_brackets = |year: Option<u32>| year.map_or("".into(), |year| format!(" ({year})"));
        match kind {
            Kind::Episode(it) => {
                let season = it.season.map_or("".into(), |season| format!(" S{season}"));
                let (first, last) = it.episodes.into_inner();
                let last = (last > first).then(|| format!("-{last}"));
                let last = last.unwrap_or_default();
                it.show + &in_brackets(it.year) + &season + &format!(" E{first}{last}")
            }
            Kind::Movie { title, year } => title + &in_brackets(Some(year)),
            Kind::Unknown => "unknown".into(),
        }
    }

    /// What the parser is held to: a shape of a name a row. A name it gets
    /// wrong is a row here before it is a change above.
    #[test]
    fn what_a_name_is() {
        let table = [
            // a season and an episode, and the same show however it is written
            ("Some.Show.S01E02.1080p.WEB.x264-GRP.mkv", "some show S1 E2"),
            ("[Grp] Some Show - S01E03 [x265] .mkv", "some show S1 E3"),
            ("some_show_s1e2.MP4", "some show S1 E2"),
            ("Some Show - S01 E02 - Title.mkv", "some show S1 E2"),
            ("Some Show 1x02 1920x1080.avi", "some show S1 E2"),
            ("Some Show 1920x1080.avi", "unknown"),
            ("Some Show S00E05.mkv", "some show S0 E5"),
            // several in one file
            ("Some.Show.S01E01E02.mkv", "some show S1 E1-2"),
            ("Some Show S01E01-E02.mkv", "some show S1 E1-2"),
            ("Some Show - 01-03 [1080p].mkv", "some show E1-3"),
            // an episode alone, and a recap between two
            ("[Grp] Some Show - 12 [1080p][4F2A].mkv", "some show E12"),
            ("[Grp]_Some_Show_-_12v2_(720p).mkv", "some show E12"),
            ("[Grp] Some Show - 12.5 [1080p].mkv", "some show S0 E12"),
            ("Some Show - 1071 - Title.mkv", "some show E1071"),
            ("Some Show - Episode 12.mkv", "some show E12"),
            ("Some Show Ep. 12.mkv", "some show E12"),
            ("Some Show Ep12.mkv", "some show E12"),
            ("Some.Show.E12.mkv", "some show E12"),
            ("[Grp] Some Show S2 - 05.mkv", "some show S2 E5"),
            ("Some Show Season 2 Episode 5.mkv", "some show S2 E5"),
            // a year, and other numbers and signs in a title
            ("Some.Show.2019.S01E02.mkv", "some show (2019) S1 E2"),
            ("Some Show (2019) - 02.mkv", "some show (2019) E2"),
            ("1923.S01E02.mkv", "1923 S1 E2"),
            ("Some Show 2 - 05.mkv", "some show 2 E5"),
            ("9-1-1 S05E03.mkv", "9 1 1 S5 E3"),
            ("S.W.A.T. S02E01.mkv", "s w a t S2 E1"),
            ("Grey's Anatomy S01E02.mkv", "greys anatomy S1 E2"),
            // a movie is known by its year
            ("Movie.Title.2017.1080p.BluRay.mkv", "movie title (2017)"),
            ("Blade Runner 2049 (2017).mkv", "blade runner 2049 (2017)"),
            ("Blade Runner 2049.mkv", "unknown"),
            ("2012 (2009).mkv", "2012 (2009)"),
            ("Rocky - 2 (1979).mkv", "rocky 2 (1979)"),
            // no show in the name, no video, no file
            ("01.mkv", "unknown"),
            ("S01E02 - Title.mkv", "unknown"),
            ("Episode 12.mkv", "unknown"),
            ("[Grp][12].mkv", "unknown"),
            ("Some Show - 12.flac", "unknown"),
            ("https://example.com/Some.Show.S01E02.mkv", "unknown"),
            // letters of several bytes, numbers too long to be one
            ("進撃の巨人 - 12.mkv", "進撃の巨人 E12"),
            ("Pokémon – É5 第12話 – 99999999999999.mkv", "unknown"),
            ("Some Show S01E01-4294967295.mkv", "some show S1 E1"),
        ];
        for (name, is) in table {
            assert_eq!(said(parse(name)), is, "{name}");
        }
    }
}
