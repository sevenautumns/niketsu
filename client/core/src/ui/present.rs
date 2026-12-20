//! What a front end shows, worked out once: how a chat line reads, what a
//! row of the users or of the playlist says, the phrases for the state of
//! the library and of the room. A front end draws these values and decides
//! nothing about them. They follow `client/ui/DESIGN.md` §4, §5 and §8.

use std::cmp::Reverse;
use std::fmt;
use std::time::{Duration, SystemTime};

use arcstr::ArcStr;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use serde::{Deserialize, Serialize};
use strum::VariantArray;

use super::{Action, MessageLevel, MessageSource, Offered, PlayerMessage};
use crate::file_database::{FileEntry, FileStore};
use crate::playlist::{Playlist, Video};
use crate::room::{RoomName, UserList};
use crate::user::UserStatus;

/// What a colour means. Each front end maps a tone to its theme once, and
/// never shows a meaning by colour alone. A page is told it by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Tone {
    /// Nothing special: chat messages, list rows.
    Normal,
    /// Context, not content: timestamps, what a user did, log lines.
    Muted,
    /// Where you are: the focus, the cursor, the playing video.
    Accent,
    /// As it should be: ready, an active share.
    Good,
    /// Needs attention soon: not ready, not in your library, warnings.
    Warning,
    /// It did not work.
    Error,
}

/// A pane of the main window. A front end titles the pane with this word,
/// and so does a list of what can be done in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, VariantArray)]
pub enum Pane {
    Users,
    Chat,
    /// Where a chat message is written.
    Message,
    Library,
    Playlist,
}

impl Pane {
    /// Every pane.
    pub const ALL: &'static [Pane] = <Pane as VariantArray>::VARIANTS;

    /// What the panes are called together, where a front end lists how to
    /// get from one to the other.
    pub const TOGETHER: &'static str = "Panes";

    /// The title of the pane.
    pub const fn title(self) -> &'static str {
        match self {
            Pane::Users => "Users",
            Pane::Chat => "Chat",
            Pane::Message => "Message",
            Pane::Library => "Library",
            Pane::Playlist => "Playlist",
        }
    }
}

/// A field the user types into. A front end shows its label where the
/// field has one, and its placeholder while it is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, VariantArray)]
pub enum TextField {
    Username,
    Room,
    Password,
    Relay,
    Port,
    /// A chat message.
    Message,
    /// A library folder to add.
    LibraryFolder,
    LibrarySearch,
    PlaylistSearch,
    SavedPlaylistSearch,
    /// An action typed by its name.
    CommandLine,
    /// What the help is to show of what it lists.
    HelpFilter,
}

impl TextField {
    /// Every text field.
    pub const ALL: &'static [TextField] = <TextField as VariantArray>::VARIANTS;

    /// The name of the field.
    pub const fn label(self) -> &'static str {
        match self {
            TextField::Username => "Username",
            TextField::Room => "Room",
            TextField::Password => "Password",
            TextField::Relay => Action::SetRelay.label(),
            TextField::Port => Action::SetPort.label(),
            TextField::Message => Pane::Message.title(),
            TextField::LibraryFolder => "Folder",
            TextField::LibrarySearch => Action::SearchLibrary.label(),
            TextField::PlaylistSearch => Action::SearchPlaylist.label(),
            TextField::SavedPlaylistSearch => Action::OpenSavedPlaylists.title(),
            TextField::CommandLine => Action::OpenCommandLine.label(),
            TextField::HelpFilter => Action::FilterHelp.label(),
        }
    }

    /// What to type, shown while the field is empty.
    pub const fn placeholder(self) -> &'static str {
        match self {
            TextField::Username => "Your name in the room",
            TextField::Room => "Room name",
            TextField::Password => "Room password, if it has one",
            TextField::Relay => "Address, like relay.niketsu.de",
            TextField::Port => "Number, like 7766",
            TextField::Message => "Message to the room",
            TextField::LibraryFolder => "Folder with videos",
            TextField::LibrarySearch | TextField::PlaylistSearch => "Part of a name",
            TextField::SavedPlaylistSearch => "Part of a room name or a date",
            TextField::CommandLine => "Name of an action",
            TextField::HelpFilter => "Part of a name or a key",
        }
    }
}

/// A control of the player, where a front end draws the player's controls
/// itself and mpv does not. It shows a glyph; this is its name for a user who
/// does not see that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, VariantArray)]
pub enum PlayerControl {
    Resume,
    Pause,
    Position,
    SkipBack,
    SkipForward,
    FullScreen,
    LeaveFullScreen,
    /// Opens the three below.
    Playback,
    Speed,
    Audio,
    Subtitles,
}

impl PlayerControl {
    /// Every control.
    pub const ALL: &'static [PlayerControl] = <PlayerControl as VariantArray>::VARIANTS;

    /// The name of the control.
    pub const fn label(self) -> &'static str {
        match self {
            PlayerControl::Resume => "Play",
            PlayerControl::Pause => "Pause",
            PlayerControl::Position => "Position",
            PlayerControl::SkipBack => "Back 10 seconds",
            PlayerControl::SkipForward => "Forward 10 seconds",
            PlayerControl::FullScreen => "Full screen",
            PlayerControl::LeaveFullScreen => "Leave full screen",
            PlayerControl::Playback => "Playback",
            PlayerControl::Speed => "Speed",
            PlayerControl::Audio => "Audio",
            PlayerControl::Subtitles => "Subtitles",
        }
    }

    /// How far [`SkipBack`](Self::SkipBack) and
    /// [`SkipForward`](Self::SkipForward) go.
    pub const SKIP: Duration = Duration::from_secs(10);

    /// The speeds to choose from, the slowest first.
    pub const SPEEDS: &'static [f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

    /// Heads what reaches everyone in the room.
    pub const FOR_THE_ROOM: &'static str = "For the whole room";
    /// Heads what the room does not hear of.
    pub const ONLY_FOR_YOU: &'static str = "Only for you";
    /// The choice of no subtitles.
    pub const NO_SUBTITLES: &'static str = "None";
}

/// A playback speed the way a person reads it: `1.25×`.
pub fn speed_name(speed: f64) -> String {
    format!("{speed}×")
}

/// What a track of a video is called, by its title and the name of its
/// language as far as the file has them, or by its `number`.
pub fn track_name(number: i64, title: Option<&str>, language: Option<&str>) -> String {
    match (title, language) {
        (Some(title), Some(language))
            if !title.to_lowercase().contains(&language.to_lowercase()) =>
        {
            format!("{language}: {title}")
        }
        (Some(name), _) | (None, Some(name)) => name.to_string(),
        (None, None) => format!("Track {number}"),
    }
}

/// How far back the recently added videos go. A page names it by its name.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, VariantArray, Serialize, Deserialize,
)]
pub enum Timespan {
    Day,
    Week,
    #[default]
    Month,
}

impl Timespan {
    /// Every time span, from the shortest to the longest.
    pub const ALL: &'static [Timespan] = <Timespan as VariantArray>::VARIANTS;

    /// The time span in words.
    pub const fn label(self) -> &'static str {
        match self {
            Timespan::Day => "Past day",
            Timespan::Week => "Past week",
            Timespan::Month => "Past month",
        }
    }

    /// How long ago a video may have come into the library to count.
    pub const fn duration(self) -> Duration {
        const DAY: u64 = 24 * 60 * 60;
        match self {
            Timespan::Day => Duration::from_secs(DAY),
            Timespan::Week => Duration::from_secs(7 * DAY),
            Timespan::Month => Duration::from_secs(30 * DAY),
        }
    }
}

/// A time span reads as its label where a front end lists the spans to
/// pick from.
impl fmt::Display for Timespan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// How many entries a list holds at most that core makes for a front end
/// to show: what a search found, of the library, the playlist or the
/// saved playlists, and the recently added videos. One number for all of
/// them and for both front ends, which show what they are given and cut
/// nothing off themselves. A list that is cut off says so, see
/// [`cut_off_note`].
pub const LISTED_AT_MOST: usize = 1_000;

/// The recently added videos: those that came into `library` within
/// `timespan` before `now`, the newest first, and of more than
/// [`LISTED_AT_MOST`] the newest. When a video came is the time
/// its file was last changed; one without such a time, or with one that
/// lies after `now`, is none of them.
pub fn recently_added(library: &FileStore, timespan: Timespan, now: SystemTime) -> Vec<Video> {
    let came = |file: &FileEntry| {
        let came = *file.modified()?;
        let ago = now.duration_since(came).ok()?;
        (ago <= timespan.duration()).then_some(came)
    };
    let mut recent: Vec<(SystemTime, Video)> = library
        .iter()
        .filter_map(|file| Some((came(file)?, Video::from(&file.file_name_arc()))))
        .collect();
    // two that came together stay in the order of the library
    recent.sort_by_key(|(came, _)| Reverse(*came));
    let newest = recent.into_iter().take(LISTED_AT_MOST);
    newest.map(|(_, video)| video).collect()
}

/// A list core makes for a front end that can be empty: what a search
/// found, of the library, the playlist or the saved playlists, or the
/// videos recently added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum Listed {
    Found,
    RecentlyAdded,
}

/// What a front end says in place of the rows of an empty list, and the
/// tone to say it in, so that an empty list is not taken for one still
/// coming.
pub const fn nothing_listed(list: Listed) -> (&'static str, Tone) {
    let note = match list {
        Listed::Found => "Nothing found",
        Listed::RecentlyAdded => "Nothing was added in this time span",
    };
    (note, Tone::Muted)
}

/// Whether a switch of the settings is on, in words.
pub const fn switch(on: bool) -> &'static str {
    match on {
        true => "On",
        false => "Off",
    }
}

/// What a front end shows while this user shares the playing video, and
/// the tone to show it in. Nothing while they do not: that is the normal
/// state.
pub const fn sharing_note(sharing: bool) -> Option<(&'static str, Tone)> {
    match sharing {
        true => Some(("Sharing", Tone::Good)),
        false => None,
    }
}

/// A position in a video the way a person reads it: `12:34`, and
/// `1:02:03` from an hour on.
pub fn clock(position: Duration) -> String {
    let seconds = position.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// A line of the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    /// When the line was written, as the hour and minute of the day.
    pub time: String,
    /// Who wrote it, if a user wrote it.
    pub author: Option<ArcStr>,
    pub text: String,
    pub tone: Tone,
    /// Whether this front end's user wrote it.
    pub own: bool,
    /// Whether it is said over a video that is alone on the screen: what
    /// another user did to the playback, and what went wrong. The rest
    /// waits in the chat.
    pub over_video: bool,
}

impl ChatLine {
    /// How `message` reads to the user called `me`. Where a line comes from
    /// shows in its tone and its author, never in a heading of its own.
    pub fn new(message: &PlayerMessage, me: &str) -> Self {
        let author = match &message.source {
            MessageSource::UserMessage(name) => Some(name.clone()),
            MessageSource::UserAction(_)
            | MessageSource::Playback(_)
            | MessageSource::Room
            | MessageSource::Internal => None,
        };
        Self {
            time: message.timestamp.format("%H:%M").to_string(),
            own: author.as_ref().is_some_and(|author| author.as_str() == me),
            author,
            text: message.message.clone(),
            tone: Self::tone(&message.source, message.level),
            over_video: match (&message.source, message.level) {
                (_, MessageLevel::Warn | MessageLevel::Error) => true,
                (MessageSource::Playback(actor), _) => actor.as_str() != me,
                _ => false,
            },
        }
    }

    /// The one mapping of where a line comes from, and how grave it is, to
    /// a tone.
    fn tone(source: &MessageSource, level: MessageLevel) -> Tone {
        match (level, source) {
            (MessageLevel::Error, _) => Tone::Error,
            (MessageLevel::Warn, _) => Tone::Warning,
            (
                MessageLevel::Normal
                | MessageLevel::Success
                | MessageLevel::Debug
                | MessageLevel::Trace,
                MessageSource::UserMessage(_),
            ) => Tone::Normal,
            // what a user did, and what the room or niketsu reports
            (
                MessageLevel::Normal
                | MessageLevel::Success
                | MessageLevel::Debug
                | MessageLevel::Trace,
                MessageSource::UserAction(_)
                | MessageSource::Playback(_)
                | MessageSource::Room
                | MessageSource::Internal,
            ) => Tone::Muted,
        }
    }
}

/// A user of the room, as a row of the user list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRow {
    pub name: ArcStr,
    pub is_me: bool,
    pub is_host: bool,
    pub ready: bool,
    /// Whether the user shares the playing video.
    pub shares_playing: bool,
}

impl UserRow {
    /// Marks the row of this front end's user.
    pub const YOU: &'static str = "you";
    /// Marks the row of the user the room follows.
    pub const HOST: &'static str = "host";
    /// Marks the row of a user who shares the playing video.
    pub const SHARES: &'static str = "shares this video";

    /// The rows of `users`, for the user `me`.
    pub fn all(users: &UserList, me: &UserStatus) -> Vec<Self> {
        users
            .iter()
            .map(|user| Self {
                name: user.name.clone(),
                is_me: user.name == me.name,
                is_host: user.hosts,
                ready: user.ready,
                shares_playing: user.offers.is_some(),
            })
            .collect()
    }

    /// Whether the user is ready, in words.
    pub const fn status(&self) -> &'static str {
        match self.ready {
            true => "Ready",
            false => "Not ready",
        }
    }

    /// The tone of [`status`](Self::status).
    pub const fn tone(&self) -> Tone {
        match self.ready {
            true => Tone::Good,
            false => Tone::Warning,
        }
    }

    /// What marks the row besides its name and status, in the order to
    /// show it.
    pub fn markers(&self) -> impl Iterator<Item = &'static str> {
        [
            (self.is_me, Self::YOU),
            (self.is_host, Self::HOST),
            (self.shares_playing, Self::SHARES),
        ]
        .into_iter()
        .filter_map(|(applies, marker)| applies.then_some(marker))
    }
}

/// Who the room waits for, or how many users it has while it waits for
/// nobody, in words.
pub fn waiting_note(users: &[UserRow]) -> (String, Tone) {
    let all = users.len();
    let waits: Vec<&str> = users
        .iter()
        .filter(|user| !user.ready)
        .map(|user| user.name.as_str())
        .collect();
    match (waits.len(), all) {
        (0, 1) => ("1 user".to_string(), Tone::Muted),
        (0, _) => (format!("{all} users"), Tone::Muted),
        (count, _) => {
            let names = waits.join(", ");
            let note = format!("{count} of {all} not ready: {names}");
            (note, Tone::Warning)
        }
    }
}

/// What a name too long for its row ends in, in every list of both front
/// ends, so that a name that is cut shows as cut.
pub const CUT_NAME_END: &str = "…";

/// A video of the playlist, as a row of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRow {
    pub name: String,
    pub playing: bool,
    /// Whether this user has the video. A video that is a URL counts as in
    /// the library: there is nothing to have.
    pub in_library: bool,
}

impl PlaylistRow {
    /// Marks the playing video. Never the cursor's mark.
    pub const PLAYING: &'static str = "▶";
    /// Marks a video this user has nothing to play from, at the end of its
    /// row. It shares no glyph with [`PLAYING`](Self::PLAYING) or the TUI's
    /// cursor.
    pub const NOT_IN_LIBRARY_MARK: &'static str = "!";
    /// What a video is that this user has nothing to play from.
    pub const NOT_IN_LIBRARY: &'static str = "not in your library";

    /// The rows of `playlist` while `playing` plays, for a user with
    /// `library`.
    pub fn all(playlist: &Playlist, playing: Option<&Video>, library: &FileStore) -> Vec<Self> {
        playlist
            .iter()
            .map(|video| Self {
                name: video.as_str().to_string(),
                playing: playing == Some(video),
                in_library: video.is_url() || library.find_file(video.as_str()).is_some(),
            })
            .collect()
    }

    /// The tone of the row's name: where the room is, else whether the
    /// user has the video.
    pub const fn tone(&self) -> Tone {
        match (self.playing, self.in_library) {
            (true, _) => Tone::Accent,
            (false, false) => Tone::Warning,
            (false, true) => Tone::Normal,
        }
    }

    /// The mark at the end of the row, with the tone to draw it in, so that
    /// colour is not the only sign. Nothing for a video that is where it
    /// should be.
    pub const fn mark(&self) -> Option<(&'static str, Tone)> {
        match self.in_library {
            true => None,
            false => Some((Self::NOT_IN_LIBRARY_MARK, Tone::Warning)),
        }
    }
}

/// What a playlist says of the videos its user has no file for: how many
/// there are, in words. Nothing while there is none.
pub fn not_in_library_note(rows: &[PlaylistRow]) -> Option<(String, Tone)> {
    let missing = rows.iter().filter(|row| !row.in_library).count();
    let note = format!("{missing} {}", PlaylistRow::NOT_IN_LIBRARY);
    (missing > 0).then_some((note, Tone::Warning))
}

/// What the library is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryStatus {
    /// A scan of the library folders is running and this many percent
    /// done.
    Scanning(u8),
    /// The library holds this many videos.
    Ready { videos: usize },
}

impl LibraryStatus {
    /// What a front end says where the library would be searched, while
    /// it has no folders and so nothing to find.
    pub const NO_FOLDERS: &'static str = "The library has no folders yet";

    /// The status of a library that holds `videos` videos, with `progress`
    /// of a scan done: a ratio, 1 once the scan has finished.
    pub fn new(progress: f32, videos: usize) -> Self {
        if progress >= 1.0 || progress.is_nan() {
            return Self::Ready { videos };
        }
        Self::Scanning((progress.max(0.0) * 100.0) as u8)
    }

    /// The status in words.
    pub fn phrase(&self) -> String {
        match self {
            Self::Scanning(percent) => format!("Scanning {percent}%"),
            Self::Ready { videos } => video_count(*videos),
        }
    }
}

/// The port typed into the settings, read the one way both front ends
/// read it: a number from 1 to 65535. `None` for anything else, which is
/// not taken over.
pub fn typed_port(typed: &str) -> Option<u16> {
    typed.parse::<u16>().ok().filter(|port| *port != 0)
}

/// What is said of a port that is not one.
const NOT_A_PORT: &str = "The port is a number from 1 to 65535.";

/// What a front end says while the port typed into the settings is not a
/// port, and the tone to say it in. Nothing while it is one.
pub fn port_note(typed: &str) -> Option<(&'static str, Tone)> {
    typed_port(typed)
        .is_none()
        .then_some((NOT_A_PORT, Tone::Warning))
}

/// Why a line typed into the TUI's command line was not done. Each holds
/// what was typed where something else was expected.
#[derive(Debug, Clone, PartialEq, Eq, strum::EnumIter)]
pub enum LineError {
    /// The line does not start with the name of a command.
    NoAction(String),
    /// What the parameter of this name stands for is not given.
    NotGiven(&'static str),
    /// A quote is opened and not closed.
    OpenQuote,
    /// The words do not part into what the action takes: two names, one
    /// with a space, and no quotes.
    NotParted,
    /// No video of the playlist has this name.
    NoVideo(String),
    /// This is nothing to add: neither a URL nor the name of a video.
    NotAVideo(String),
    /// No library folder has this name.
    NoFolder(String),
    /// No theme has this name.
    NoTheme(String),
    /// No time span has this name.
    NoTimespan(String),
    /// This is not a port.
    NoPort(String),
    /// The playlist has no such place: not a number, or not one of its
    /// places, which count from 1.
    NoPosition(String),
}

impl LineError {
    /// The error as the footer says it.
    pub fn sentence(&self) -> String {
        match self {
            LineError::NoAction(typed) => format!("There is no command called \"{typed}\"."),
            LineError::NotGiven(parameter) => format!("The {parameter} is not given."),
            LineError::OpenQuote => "A quote is not closed.".to_string(),
            LineError::NotParted => "Put a name with a space in double quotes.".to_string(),
            LineError::NoVideo(typed) => {
                format!("There is no video called \"{typed}\" in the playlist.")
            }
            LineError::NotAVideo(typed) => {
                format!("This is neither a URL nor the name of a video: \"{typed}\".")
            }
            LineError::NoFolder(typed) => {
                format!("There is no library folder called \"{typed}\".")
            }
            LineError::NoTheme(typed) => format!("There is no theme called \"{typed}\"."),
            LineError::NoTimespan(typed) => {
                format!("There is no time span called \"{typed}\".")
            }
            LineError::NoPort(_) => NOT_A_PORT.to_string(),
            LineError::NoPosition(typed) => {
                format!("There is no position \"{typed}\" in the playlist; positions count from 1.")
            }
        }
    }
}

/// What a front end says at a list of `shown` entries that core cut off
/// at [`LISTED_AT_MOST`], and the tone to say it in. Nothing at a shorter
/// list: that is the normal state. A list that is exactly as long as it
/// may be is taken as cut off, which core does not tell apart.
pub fn cut_off_note(shown: usize) -> Option<(String, Tone)> {
    let note = || {
        format!(
            "Only the first {} results are shown",
            grouped(LISTED_AT_MOST)
        )
    };
    (shown >= LISTED_AT_MOST).then(|| (note(), Tone::Muted))
}

/// A number the way a person reads it: `1,000`, not `1000`.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// How many videos something holds or is about, in words: "1 video",
/// "3 videos".
pub fn video_count(videos: usize) -> String {
    match videos {
        1 => "1 video".to_string(),
        _ => format!("{videos} videos"),
    }
}

/// Whether [`Action::StreamFromUser`](super::Action::StreamFromUser) has
/// anything to do: it is `offered`, the playing video is not in this user's
/// library, and another user shares it. A front end offers the action only
/// then.
pub fn can_stream_from_user(offered: Offered, playlist: &[PlaylistRow], users: &[UserRow]) -> bool {
    let missing = |video: &PlaylistRow| video.playing && !video.in_library;
    let shared = |user: &UserRow| user.shares_playing && !user.is_me;
    offered.contains(Action::StreamFromUser)
        && playlist.iter().any(missing)
        && users.iter().any(shared)
}

/// Whether [`Action::ShareVideo`](super::Action::ShareVideo) has anything
/// to do: it is `offered`, a video plays, and this user has a file of it in
/// their library. A video that is a URL is no file. A front end that offers
/// the action by a control offers it only then.
pub fn can_share_video(offered: Offered, playing: Option<&Video>, library: &FileStore) -> bool {
    let has_file = |video: &Video| library.find_file(video.as_str()).is_some();
    offered.contains(Action::ShareVideo) && playing.is_some_and(has_file)
}

/// Whether this user is in a room, and in which.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum RoomStatus {
    #[default]
    NotInRoom,
    /// The user asked for a room, and neither is in it nor was told why not.
    Joining { name: RoomName },
    InRoom {
        name: RoomName,
        /// Whether this user hosts the room. Who hosts shows on the host's
        /// row of the user list, not in the phrase.
        hosting: bool,
    },
}

impl RoomStatus {
    /// The status in words.
    pub fn phrase(&self) -> String {
        match self {
            Self::NotInRoom => "Not in a room".to_string(),
            Self::Joining { name } => format!("Joining room {name}"),
            Self::InRoom { name, .. } => format!("Room {name}"),
        }
    }

    /// The tone of [`phrase`](Self::phrase): being in no room is the
    /// exception.
    pub const fn tone(&self) -> Tone {
        match self {
            Self::NotInRoom => Tone::Warning,
            Self::Joining { .. } => Tone::Accent,
            Self::InRoom { .. } => Tone::Normal,
        }
    }
}

/// Whether the help shows `action`, triggered by the keys it names as
/// `keys`, for what was typed into its filter. Everything is shown for
/// nothing typed. The action is found by its label and its keys, as a
/// search finds a name, or by what it does: each word typed is part of
/// its description.
pub fn help_fits(query: &str, action: Action, keys: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let named = format!("{} {keys}", action.label());
    let matcher = SkimMatcherV2::default().ignore_case();
    let description = action.description().to_lowercase();
    let described = query
        .split_whitespace()
        .all(|word| description.contains(&word.to_lowercase()));
    matcher.fuzzy_match(&named, query).is_some() || described
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_help_finds_an_action_by_its_label_its_keys_or_what_it_does() {
        let fits = |query, action, keys| help_fits(query, action, keys);
        assert!(fits("", Action::Quit, ""), "nothing typed shows all");
        assert!(fits("undo", Action::UndoPlaylistChange, "Ctrl+Z"));
        assert!(fits("ctrl+z", Action::UndoPlaylistChange, "Ctrl+Z"));
        assert!(fits("srch lib", Action::SearchLibrary, "Ctrl+F"));
        // by the words of what it does
        assert!(fits("whole room", Action::UndoPlaylistChange, ""));
        assert!(!fits("ctrl+z", Action::SearchLibrary, "Ctrl+F"));
        assert!(!fits("whole kitchen", Action::UndoPlaylistChange, ""));
    }

    use std::path::PathBuf;

    use chrono::{Local, TimeZone};

    use super::*;
    use crate::ui::{PlayerMessageInner, ends_as_an_error};

    fn message(source: MessageSource, level: MessageLevel) -> PlayerMessage {
        let timestamp = Local
            .with_ymd_and_hms(2026, 1, 2, 20, 15, 42)
            .single()
            .expect("a time that exists once");
        PlayerMessageInner {
            message: "ready when you are".to_string(),
            source,
            level,
            timestamp,
        }
        .into()
    }

    #[test]
    fn every_pane_has_a_title_of_its_own() {
        let mut titles = std::collections::HashSet::from([Pane::TOGETHER]);
        for pane in Pane::ALL {
            let title = pane.title();
            assert!(titles.insert(title), "{pane:?} shares its title");
            assert!(title.starts_with(char::is_uppercase), "{title:?}");
            assert!(title.ends_with(char::is_alphanumeric), "{title:?}");
        }
    }

    #[test]
    fn every_control_of_the_player_has_a_name_of_its_own() {
        let mut names = std::collections::HashSet::new();
        for control in PlayerControl::ALL {
            assert!(names.insert(control.label()), "{control:?} shares its name");
        }
    }

    #[test]
    fn a_skip_goes_as_far_as_its_name_says() {
        let far = format!("{} seconds", PlayerControl::SKIP.as_secs());
        for skip in [PlayerControl::SkipBack, PlayerControl::SkipForward] {
            assert!(skip.label().ends_with(&far), "{skip:?}");
        }
    }

    #[test]
    fn a_track_is_called_by_what_the_file_says_of_it() {
        assert_eq!(track_name(2, None, None), "Track 2");
        assert_eq!(track_name(2, None, Some("English")), "English");
        assert_eq!(track_name(2, Some("Signs"), None), "Signs");
        let both = track_name(2, Some("Signs"), Some("English"));
        assert_eq!(both, "English: Signs");
        let twice = track_name(2, Some("Full english"), Some("English"));
        assert_eq!(twice, "Full english");
    }

    #[test]
    fn the_room_says_who_it_waits_for() {
        let user = |name: &str, ready| UserRow {
            name: name.into(),
            is_me: false,
            is_host: false,
            ready,
            shares_playing: false,
        };
        let note = |users: &[UserRow]| waiting_note(users);
        let (alice, bob) = (user("alice", true), user("bob", true));
        assert_eq!(
            note(std::slice::from_ref(&alice)),
            ("1 user".into(), Tone::Muted)
        );
        let both = [alice.clone(), bob];
        assert_eq!(note(&both), ("2 users".into(), Tone::Muted));
        let waits = [alice, user("carol", false), user("dave", false)];
        let said = "2 of 3 not ready: carol, dave".to_string();
        assert_eq!(note(&waits), (said, Tone::Warning));
    }

    #[test]
    fn over_a_video_stands_what_others_did_to_it_and_what_went_wrong() {
        let over = |source, level| {
            let message = PlayerMessage::new("said", source, level);
            ChatLine::new(&message, "alice").over_video
        };
        let normal = MessageLevel::Normal;
        assert!(over(MessageSource::Playback("bob".into()), normal));
        assert!(!over(MessageSource::Playback("alice".into()), normal));
        assert!(!over(MessageSource::UserAction("bob".into()), normal));
        assert!(!over(MessageSource::UserMessage("bob".into()), normal));
        assert!(!over(MessageSource::Room, normal));
        assert!(over(MessageSource::Room, MessageLevel::Warn));
        assert!(over(MessageSource::Internal, MessageLevel::Error));
    }

    #[test]
    fn a_placeholder_says_what_to_type() {
        for field in TextField::ALL {
            let (label, placeholder) = (field.label(), field.placeholder());
            assert!(label.starts_with(char::is_uppercase), "{label:?}");
            assert!(
                placeholder.starts_with(char::is_uppercase),
                "{placeholder:?}"
            );
            assert_ne!(label, placeholder, "{field:?} repeats its label");
            // what to type, not that one may type
            let first = placeholder.split(' ').next().expect("a word");
            assert!(
                !["Enter", "Type", "Write", "Choose"].contains(&first),
                "{placeholder:?} tells the user to type"
            );
            assert!(
                placeholder.ends_with(char::is_alphanumeric),
                "{placeholder:?}"
            );
        }
    }

    #[test]
    fn time_spans_grow_and_each_has_its_words() {
        let mut labels = std::collections::HashSet::new();
        for span in Timespan::ALL {
            assert!(labels.insert(span.label()), "{span:?} shares its label");
        }
        let durations: Vec<Duration> = Timespan::ALL.iter().map(|span| span.duration()).collect();
        assert!(durations.is_sorted_by(|shorter, longer| shorter < longer));
        assert_eq!(Timespan::Day.duration(), Duration::from_secs(86_400));
        assert_eq!(Timespan::default(), Timespan::Month);
    }

    const HOUR: Duration = Duration::from_secs(60 * 60);
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    /// A moment far enough from the first one a clock knows that a video
    /// can be months older.
    fn noon() -> SystemTime {
        SystemTime::UNIX_EPOCH + 20_000 * DAY
    }

    fn file(name: &str, modified: Option<SystemTime>) -> FileEntry {
        FileEntry::new(
            name.to_string(),
            PathBuf::from(format!("/videos/{name}")),
            modified,
        )
    }

    fn names(videos: &[Video]) -> Vec<&str> {
        videos.iter().map(|video| video.as_str()).collect()
    }

    #[test]
    fn recently_added_videos_are_those_of_the_time_span_newest_first() {
        let now = noon();
        let library = FileStore::from_iter([
            file("a week old.mkv", Some(now - 6 * DAY)),
            file("an hour old.mkv", Some(now - HOUR)),
            file("months old.mkv", Some(now - 90 * DAY)),
            file("three weeks old.mkv", Some(now - 21 * DAY)),
        ]);
        let recent = |span| recently_added(&library, span, now);

        assert_eq!(names(&recent(Timespan::Day)), ["an hour old.mkv"]);
        assert_eq!(
            names(&recent(Timespan::Week)),
            ["an hour old.mkv", "a week old.mkv"]
        );
        assert_eq!(
            names(&recent(Timespan::Month)),
            ["an hour old.mkv", "a week old.mkv", "three weeks old.mkv"]
        );
    }

    #[test]
    fn a_video_counts_up_to_the_end_of_its_time_span() {
        let now = noon();
        let library = FileStore::from_iter([
            file("just in.mkv", Some(now - DAY)),
            file("just out.mkv", Some(now - DAY - Duration::from_secs(1))),
            file("now.mkv", Some(now)),
        ]);
        let recent = recently_added(&library, Timespan::Day, now);
        assert_eq!(names(&recent), ["now.mkv", "just in.mkv"]);
    }

    #[test]
    fn a_video_without_a_time_or_from_the_future_is_not_recently_added() {
        let now = noon();
        let library = FileStore::from_iter([
            file("no time.mkv", None),
            file("tomorrow.mkv", Some(now + DAY)),
        ]);
        for span in Timespan::ALL {
            assert_eq!(recently_added(&library, *span, now), []);
        }
        assert_eq!(
            recently_added(&FileStore::default(), Timespan::Month, now),
            []
        );
    }

    #[test]
    fn of_too_many_recently_added_videos_the_newest_are_left() {
        let now = noon();
        let second = Duration::from_secs(1);
        let most = u32::try_from(LISTED_AT_MOST).expect("a small number");
        // one more than there may be, each a second older than the one before
        let files = (0..=most).map(|age| file(&format!("{age:04}.mkv"), Some(now - age * second)));
        let recent = recently_added(&FileStore::from_iter(files), Timespan::Day, now);

        assert_eq!(recent.len(), LISTED_AT_MOST);
        assert_eq!(recent[0].as_str(), "0000.mkv");
        let oldest_left = format!("{:04}.mkv", most - 1);
        assert_eq!(recent[recent.len() - 1].as_str(), oldest_left);
    }

    #[test]
    fn videos_that_came_together_stay_in_the_order_of_the_library() {
        let now = noon();
        let together = Some(now - HOUR);
        let library = FileStore::from_iter([
            file("b.mkv", together),
            file("c.mkv", together),
            file("a.mkv", together),
        ]);
        let recent = recently_added(&library, Timespan::Day, now);
        assert_eq!(names(&recent), ["a.mkv", "b.mkv", "c.mkv"]);
    }

    #[test]
    fn a_list_that_was_cut_off_says_so_and_a_shorter_one_says_nothing() {
        assert_eq!(cut_off_note(0), None);
        assert_eq!(cut_off_note(LISTED_AT_MOST - 1), None);
        let cut_off = (
            "Only the first 1,000 results are shown".to_string(),
            Tone::Muted,
        );
        assert_eq!(cut_off_note(LISTED_AT_MOST), Some(cut_off));
    }

    #[test]
    fn a_line_that_was_not_done_says_why_in_a_sentence() {
        let typed = || "frobnicate".to_string();
        let errors = [
            LineError::NoAction(typed()),
            LineError::NoVideo(typed()),
            LineError::NotAVideo(typed()),
            LineError::NoFolder(typed()),
            LineError::NoTheme(typed()),
            LineError::NoTimespan(typed()),
        ];
        for error in errors {
            let sentence = error.sentence();
            assert!(sentence.starts_with(char::is_uppercase), "{sentence}");
            assert!(sentence.ends_with('.'), "{sentence}");
            // it says what was typed, as it was typed
            assert!(sentence.contains("\"frobnicate\""), "{sentence}");
        }
        let port = LineError::NoPort("77x".to_string()).sentence();
        assert_eq!(Some(port.as_str()), port_note("77x").map(|(note, _)| note));
        // every one, whatever was typed
        for error in <LineError as strum::IntoEnumIterator>::iter() {
            let sentence = error.sentence();
            assert!(ends_as_an_error(&sentence), "{sentence}");
        }
    }

    /// What a list or the library says of itself is a status, which is no
    /// sentence and ends in no full stop (`client/ui/DESIGN.md` §8).
    #[test]
    fn a_status_ends_in_no_full_stop() {
        let mut statuses = vec![
            LibraryStatus::NO_FOLDERS.to_string(),
            video_count(1),
            video_count(3),
        ];
        statuses.extend(cut_off_note(LISTED_AT_MOST).map(|(note, _)| note));
        let empty = <Listed as strum::IntoEnumIterator>::iter();
        statuses.extend(empty.map(|list| nothing_listed(list).0.to_string()));
        for status in statuses {
            assert!(!ends_as_an_error(&status), "{status}");
        }
    }

    #[test]
    fn a_port_is_a_number_from_one_to_the_highest_and_else_says_so() {
        for (typed, port) in [("1", 1), ("7766", 7766), ("65535", 65535)] {
            assert_eq!(typed_port(typed), Some(port));
            assert_eq!(port_note(typed), None);
        }
        for typed in ["", "0", "65536", "-1", "77x", " 7766", "7.7"] {
            assert_eq!(typed_port(typed), None, "{typed:?}");
            let (note, tone) = port_note(typed).expect("a note");
            assert_eq!(tone, Tone::Warning);
            assert!(note.ends_with('.'), "an error is a sentence: {note}");
        }
    }

    #[test]
    fn a_number_is_grouped_by_thousands() {
        let grouped = [0, 7, 999, 1_000, 12_345, 123_456, 1_234_567].map(grouped);
        let expected = ["0", "7", "999", "1,000", "12,345", "123,456", "1,234,567"];
        assert_eq!(grouped, expected);
    }

    fn user(name: &str, ready: bool) -> UserStatus {
        UserStatus {
            name: name.into(),
            ready,
            ..Default::default()
        }
    }

    #[test]
    fn clock_reads_as_minutes_and_seconds() {
        assert_eq!(clock(Duration::ZERO), "0:00");
        assert_eq!(clock(Duration::from_millis(754_123)), "12:34");
        assert_eq!(clock(Duration::from_secs(59 * 60 + 59)), "59:59");
    }

    #[test]
    fn clock_has_hours_from_an_hour_on() {
        assert_eq!(clock(Duration::from_secs(3600)), "1:00:00");
        assert_eq!(clock(Duration::from_secs(3723)), "1:02:03");
    }

    #[test]
    fn chat_message_has_its_author_and_no_tone() {
        let line = ChatLine::new(
            &message(
                MessageSource::UserMessage("bob".into()),
                MessageLevel::Normal,
            ),
            "alice",
        );
        assert_eq!(
            line,
            ChatLine {
                time: "20:15".to_string(),
                author: Some("bob".into()),
                text: "ready when you are".to_string(),
                tone: Tone::Normal,
                own: false,
                over_video: false,
            }
        );
    }

    #[test]
    fn chat_message_of_the_user_is_their_own() {
        let source = MessageSource::UserMessage("alice".into());
        let line = ChatLine::new(&message(source, MessageLevel::Normal), "alice");
        assert!(line.own);
    }

    #[test]
    fn what_a_user_did_is_muted_and_has_no_author() {
        let source = MessageSource::UserAction("alice".into());
        let line = ChatLine::new(&message(source, MessageLevel::Normal), "alice");
        assert_eq!(line.tone, Tone::Muted);
        assert_eq!(line.author, None);
        assert!(!line.own);
    }

    #[test]
    fn what_the_room_or_niketsu_reports_is_muted() {
        for source in [MessageSource::Room, MessageSource::Internal] {
            for level in [
                MessageLevel::Normal,
                MessageLevel::Success,
                MessageLevel::Debug,
                MessageLevel::Trace,
            ] {
                let line = ChatLine::new(&message(source.clone(), level), "alice");
                assert_eq!(line.tone, Tone::Muted, "{source:?} at {level:?}");
                assert_eq!(line.author, None);
            }
        }
    }

    #[test]
    fn warnings_and_errors_have_their_tone_wherever_they_come_from() {
        let sources = [
            MessageSource::UserMessage("bob".into()),
            MessageSource::UserAction("bob".into()),
            MessageSource::Playback("bob".into()),
            MessageSource::Room,
            MessageSource::Internal,
        ];
        for source in sources {
            let warning = ChatLine::new(&message(source.clone(), MessageLevel::Warn), "alice");
            assert_eq!(warning.tone, Tone::Warning, "{source:?}");
            let error = ChatLine::new(&message(source.clone(), MessageLevel::Error), "alice");
            assert_eq!(error.tone, Tone::Error, "{source:?}");
        }
    }

    #[test]
    fn user_rows_mark_the_user_and_the_host() {
        let host = UserStatus {
            hosts: true,
            ..user("bob", true)
        };
        let marks = |users: &UserList, me: &str| -> Vec<(String, bool, bool)> {
            UserRow::all(users, &user(me, false))
                .into_iter()
                .map(|row| (row.name.to_string(), row.is_me, row.is_host))
                .collect()
        };
        let row = |name: &str, is_me, is_host| (name.to_string(), is_me, is_host);

        // the host is marked on whoever's screen, their own included
        let users = UserList::new("lounge".into(), [user("alice", false), host]);
        let on_alices = [row("alice", true, false), row("bob", false, true)];
        assert_eq!(marks(&users, "alice"), on_alices);
        let on_bobs = [row("alice", false, false), row("bob", true, true)];
        assert_eq!(marks(&users, "bob"), on_bobs);

        // nobody hosts for a user in no room
        let alone = UserList::new(Default::default(), [user("alice", false)]);
        assert_eq!(marks(&alone, "alice"), [row("alice", true, false)]);
    }

    #[test]
    fn user_row_says_ready_or_not_in_words_and_tone() {
        let users = UserList::new("lounge".into(), [user("alice", false), user("bob", true)]);
        let rows = UserRow::all(&users, &user("alice", false));
        let said: Vec<(&str, Tone)> = rows.iter().map(|row| (row.status(), row.tone())).collect();
        assert_eq!(said, [("Not ready", Tone::Warning), ("Ready", Tone::Good)]);
    }

    #[test]
    fn user_row_is_marked_in_one_order() {
        let row = UserRow {
            name: "alice".into(),
            is_me: true,
            is_host: true,
            ready: true,
            shares_playing: true,
        };
        let markers: Vec<&str> = row.markers().collect();
        assert_eq!(markers, ["you", "host", "shares this video"]);

        let row = UserRow {
            is_me: false,
            is_host: false,
            shares_playing: false,
            ..row
        };
        assert_eq!(row.markers().count(), 0);
    }

    #[test]
    fn playlist_rows_mark_the_playing_video_and_what_is_not_in_the_library() {
        let library = FileStore::from_iter([FileEntry::new(
            "ep1.mkv".to_string(),
            PathBuf::from("/videos/ep1.mkv"),
            None,
        )]);
        let playlist = Playlist::from_iter(["ep1.mkv", "ep2.mkv", "https://example.org/ep3"]);
        let playing = Video::from("ep2.mkv");

        let rows = PlaylistRow::all(&playlist, Some(&playing), &library);
        let marks: Vec<(&str, bool, bool)> = rows
            .iter()
            .map(|row| (row.name.as_str(), row.playing, row.in_library))
            .collect();
        assert_eq!(
            marks,
            [
                ("ep1.mkv", false, true),
                ("ep2.mkv", true, false),
                ("https://example.org/ep3", false, true),
            ]
        );
    }

    #[test]
    fn a_playlist_row_is_accent_while_it_plays_and_warns_without_a_file() {
        assert_eq!(playlist_row(false, true).tone(), Tone::Normal);
        assert_eq!(playlist_row(false, false).tone(), Tone::Warning);
        assert_eq!(playlist_row(true, true).tone(), Tone::Accent);
        assert_eq!(playlist_row(true, false).tone(), Tone::Accent);
    }

    #[test]
    fn only_a_video_that_is_not_in_the_library_has_a_mark() {
        assert_eq!(
            playlist_row(false, false).mark(),
            Some(("!", Tone::Warning))
        );
        assert_eq!(playlist_row(true, false).mark(), Some(("!", Tone::Warning)));
        assert_eq!(playlist_row(false, true).mark(), None);
        assert_eq!(playlist_row(true, true).mark(), None);
    }

    #[test]
    fn a_playlist_counts_its_videos_that_are_not_in_the_library_in_words() {
        let note = |rows: &[PlaylistRow]| not_in_library_note(rows);
        assert_eq!(note(&[]), None);
        assert_eq!(note(&[playlist_row(true, true)]), None);
        let one = [playlist_row(true, true), playlist_row(false, false)];
        let said = Some(("1 not in your library".to_string(), Tone::Warning));
        assert_eq!(note(&one), said);
        let four = [false, true, false, false].map(|playing| playlist_row(playing, false));
        let said = Some(("4 not in your library".to_string(), Tone::Warning));
        assert_eq!(note(&four), said);
    }

    #[test]
    fn a_url_in_the_playlist_counts_as_in_the_library() {
        let playlist = Playlist::from_iter(["ep1.mkv", "https://example.org/ep2"]);
        let rows = PlaylistRow::all(&playlist, None, &FileStore::default());
        assert_eq!(rows[1].mark(), None);
        let said = Some(("1 not in your library".to_string(), Tone::Warning));
        assert_eq!(not_in_library_note(&rows), said);
    }

    #[test]
    fn nothing_plays_in_a_playlist_without_a_playing_video() {
        let playlist = Playlist::from_iter(["ep1.mkv"]);
        let rows = PlaylistRow::all(&playlist, None, &FileStore::default());
        assert!(!rows[0].playing);
    }

    fn playlist_row(playing: bool, in_library: bool) -> PlaylistRow {
        PlaylistRow {
            name: "ep1.mkv".to_string(),
            playing,
            in_library,
        }
    }

    fn user_row(is_me: bool, shares_playing: bool) -> UserRow {
        UserRow {
            name: "alice".into(),
            is_me,
            is_host: false,
            ready: false,
            shares_playing,
        }
    }

    #[test]
    fn a_video_can_be_streamed_when_it_plays_is_not_in_the_library_and_is_shared() {
        let playlist = [playlist_row(false, false), playlist_row(true, false)];
        let users = [user_row(true, false), user_row(false, true)];
        assert!(can_stream_from_user(Offered::default(), &playlist, &users));
    }

    #[test]
    fn nothing_can_be_streamed_while_nothing_plays() {
        let users = [user_row(false, true)];
        assert!(!can_stream_from_user(Offered::default(), &[], &users));
        assert!(!can_stream_from_user(
            Offered::default(),
            &[playlist_row(false, false)],
            &users
        ));
    }

    #[test]
    fn a_video_in_the_library_is_not_streamed() {
        let users = [user_row(false, true)];
        assert!(!can_stream_from_user(
            Offered::default(),
            &[playlist_row(true, true)],
            &users
        ));
    }

    #[test]
    fn a_playing_video_of_the_library_can_be_shared_and_nothing_else() {
        let file = |name: &str| FileEntry::new(name.to_string(), PathBuf::from(name), None);
        let library = FileStore::from_iter([file("a.mkv"), file("b.mkv")]);
        let video = |name: &str| Video::from(name);

        assert!(can_share_video(
            Offered::default(),
            Some(&video("a.mkv")),
            &library
        ));
        // nothing plays; no file of what plays; a URL, which is no file
        assert!(!can_share_video(Offered::default(), None, &library));
        assert!(!can_share_video(
            Offered::default(),
            Some(&video("c.mkv")),
            &library
        ));
        let url = video("https://example.org/watch");
        assert!(!can_share_video(Offered::default(), Some(&url), &library));
    }

    #[test]
    fn what_a_platform_cannot_do_is_not_offered() {
        let file = FileEntry::new("ep1.mkv".to_string(), PathBuf::from("ep1.mkv"), None);
        let library = FileStore::from_iter([file]);
        let page = Offered::all_but(&[Action::ShareVideo, Action::StreamFromUser]);
        assert!(!can_share_video(
            page,
            Some(&Video::from("ep1.mkv")),
            &library
        ));
        let (playlist, users) = ([playlist_row(true, false)], [user_row(false, true)]);
        assert!(!can_stream_from_user(page, &playlist, &users));
    }

    #[test]
    fn a_video_nobody_else_shares_cannot_be_streamed() {
        let playlist = [playlist_row(true, false)];
        assert!(!can_stream_from_user(Offered::default(), &playlist, &[]));
        assert!(!can_stream_from_user(
            Offered::default(),
            &playlist,
            &[user_row(false, false)]
        ));
        assert!(!can_stream_from_user(
            Offered::default(),
            &playlist,
            &[user_row(true, true)]
        ));
    }

    #[test]
    fn library_is_scanning_until_the_scan_is_done() {
        assert_eq!(LibraryStatus::new(0.0, 0), LibraryStatus::Scanning(0));
        assert_eq!(LibraryStatus::new(0.4, 12), LibraryStatus::Scanning(40));
        assert_eq!(LibraryStatus::new(0.999, 12), LibraryStatus::Scanning(99));
        assert_eq!(
            LibraryStatus::new(1.0, 12),
            LibraryStatus::Ready { videos: 12 }
        );
    }

    #[test]
    fn library_takes_a_progress_no_scan_reports() {
        assert_eq!(LibraryStatus::new(-0.5, 0), LibraryStatus::Scanning(0));
        assert_eq!(
            LibraryStatus::new(1.5, 3),
            LibraryStatus::Ready { videos: 3 }
        );
        assert_eq!(
            LibraryStatus::new(f32::NAN, 3),
            LibraryStatus::Ready { videos: 3 }
        );
    }

    #[test]
    fn library_status_in_words() {
        assert_eq!(LibraryStatus::Scanning(40).phrase(), "Scanning 40%");
        assert_eq!(LibraryStatus::Ready { videos: 0 }.phrase(), "0 videos");
        assert_eq!(LibraryStatus::Ready { videos: 1 }.phrase(), "1 video");
        assert_eq!(LibraryStatus::Ready { videos: 12 }.phrase(), "12 videos");
    }
}
