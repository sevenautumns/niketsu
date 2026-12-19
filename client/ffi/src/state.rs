//! What niketsu shows, as an app reads it.

#[cfg(uniffi)]
use std::sync::Arc;
use std::time::SystemTime;

use niketsu::fuzzy::FuzzyEntry;
use niketsu::playlist::file::NamedPlaylist;
use niketsu::ui::{
    Action, ChatLine as CoreLine, LibraryStatus, PlayerMessage, PlaylistRow, RoomStatus, UiState,
    UserRow, can_share_video, can_stream_from_user, not_in_library_note, playlist_place,
    sharing_note, waiting_note,
};
use niketsu::util::FuzzyResult;
use serde::{Serialize, Serializer};
#[cfg(uniffi)]
use tokio::sync::{Mutex, watch};

type Tone = niketsu::ui::Tone;

/// What a colour means (`client/ui/DESIGN.md` §5).
#[cfg(uniffi)]
#[uniffi::remote(Enum)]
pub enum Tone {
    Normal,
    Muted,
    Accent,
    Good,
    Warning,
    Error,
}

/// Words, and the tone to show them in.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Said {
    pub text: String,
    pub tone: Tone,
}

impl Said {
    pub(crate) fn new(text: impl Into<String>, tone: Tone) -> Self {
        let text = text.into();
        Self { text, tone }
    }
}

#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub name: String,
    pub is_me: bool,
    pub ready: bool,
    /// Whether they are ready, in words.
    pub status: Said,
    /// What stands behind the name: that it is the user, the host.
    pub markers: Vec<String>,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            name: row.name.to_string(),
            is_me: row.is_me,
            ready: row.ready,
            status: Said::new(row.status(), row.tone()),
            markers: row.markers().map(str::to_string).collect(),
        }
    }
}

/// A video of the playlist. Its name is what it is asked for by.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistVideo {
    pub name: String,
    pub playing: bool,
    pub tone: Tone,
    /// What stands at the end of the row.
    pub mark: Option<Said>,
}

impl From<PlaylistRow> for PlaylistVideo {
    fn from(row: PlaylistRow) -> Self {
        Self {
            playing: row.playing,
            tone: row.tone(),
            mark: row.mark().map(|(mark, tone)| Said::new(mark, tone)),
            name: row.name,
        }
    }
}

#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLine {
    pub time: String,
    /// Who wrote it, if a user did.
    pub author: Option<String>,
    pub text: String,
    pub tone: Tone,
    /// Whether the user of this app wrote it.
    pub own: bool,
    /// Whether to say it for a while over a video that is alone on the
    /// screen.
    pub over_video: bool,
    #[serde(serialize_with = "millis")]
    pub written: SystemTime,
}

impl ChatLine {
    fn new(message: &PlayerMessage, me: &str) -> Self {
        let line = CoreLine::new(message, me);
        Self {
            time: line.time,
            author: line.author.map(|author| author.to_string()),
            text: line.text,
            tone: line.tone,
            own: line.own,
            over_video: line.over_video,
            written: message.timestamp.into(),
        }
    }
}

/// What the join form and the settings start from.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub username: String,
    pub room: String,
    pub password: String,
    pub relay: String,
    pub port: u16,
    pub join_on_start: bool,
    pub keep_sharing: bool,
    pub folders: Vec<String>,
}

/// A video a search found.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    /// Which characters of the name the search matched.
    pub hits: Vec<u32>,
}

impl<E: FuzzyEntry> From<FuzzyResult<E>> for Found {
    fn from(found: FuzzyResult<E>) -> Self {
        Self {
            name: found.entry.key().to_string(),
            hits: places(found.hits),
        }
    }
}

/// A saved playlist a search found.
#[cfg_attr(uniffi, derive(uniffi::Record))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlaylist {
    /// The room it is from, and when it was saved.
    pub title: String,
    /// Which characters of the title the search matched.
    pub hits: Vec<u32>,
    pub videos: Vec<String>,
}

impl From<FuzzyResult<NamedPlaylist>> for SavedPlaylist {
    fn from(found: FuzzyResult<NamedPlaylist>) -> Self {
        let videos = found.entry.videos();
        Self {
            title: found.entry.title(),
            hits: places(found.hits),
            videos: videos.iter().map(|it| it.as_str().to_string()).collect(),
        }
    }
}

/// A time, as the milliseconds since 1970 that a page counts in.
fn millis<S: Serializer>(time: &SystemTime, to: S) -> Result<S::Ok, S::Error> {
    let since = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    to.serialize_u64(since.as_millis() as u64)
}

fn places(hits: Vec<usize>) -> Vec<u32> {
    hits.into_iter().map(|hit| hit as u32).collect()
}

/// What niketsu shows at one moment. It never changes: a [`Watch`] gives the
/// next one. An app reads the parts it draws, and only those are copied.
#[cfg_attr(uniffi, derive(uniffi::Object))]
pub struct State(UiState);

impl State {
    pub(crate) fn new(state: UiState) -> Self {
        Self(state)
    }

    fn rows(&self) -> Vec<PlaylistRow> {
        let playing = self.0.playing_video.as_ref();
        PlaylistRow::all(&self.0.playlist, playing, &self.0.file_database)
    }

    fn library_status(&self) -> LibraryStatus {
        LibraryStatus::new(self.0.file_database_status, self.0.file_database.len())
    }

    fn user_rows(&self) -> Vec<UserRow> {
        UserRow::all(&self.0.user_list, &self.0.user)
    }
}

#[cfg_attr(uniffi, uniffi::export)]
impl State {
    /// Whether the user is in a room, and in which, in words.
    pub fn room(&self) -> Said {
        let room = &self.0.room_status;
        Said::new(room.phrase(), room.tone())
    }

    /// Why the user is in no room, if one was lost or could not be joined.
    pub fn room_failure(&self) -> Option<Said> {
        let why = self.0.room_failure.as_ref()?;
        Some(Said::new(why, self.0.room_status.tone()))
    }

    pub fn in_room(&self) -> bool {
        matches!(self.0.room_status, RoomStatus::InRoom { .. })
    }

    /// Whether a room was asked for that the user is not in yet, which
    /// [`State::room`] says in words.
    pub fn joining(&self) -> bool {
        matches!(self.0.room_status, RoomStatus::Joining { .. })
    }

    /// Who the room waits for, or how many users it has, in words.
    pub fn room_note(&self) -> Said {
        let (note, tone) = waiting_note(&self.user_rows());
        Said::new(note, tone)
    }

    pub fn users(&self) -> Vec<User> {
        self.user_rows().into_iter().map(User::from).collect()
    }

    pub fn ready(&self) -> bool {
        self.0.user.ready
    }

    pub fn playlist(&self) -> Vec<PlaylistVideo> {
        self.rows().into_iter().map(PlaylistVideo::from).collect()
    }

    /// What stands beside the heading of the playlist: how many of its videos
    /// are not in the library.
    pub fn playlist_note(&self) -> Option<Said> {
        not_in_library_note(&self.rows()).map(|(note, tone)| Said::new(note, tone))
    }

    /// Where in the playlist the playing video is, or how many there are, in
    /// words.
    pub fn playlist_place(&self) -> String {
        playlist_place(&self.rows())
    }

    /// The name of the playing video.
    pub fn playing(&self) -> Option<String> {
        let playing = self.0.playing_video.as_ref();
        playing.map(|video| video.as_str().to_string())
    }

    /// The lines of the chat, the oldest first.
    pub fn chat(&self) -> Vec<ChatLine> {
        let me = &self.0.user.name;
        let lines = self.0.messages.iter();
        lines.map(|line| ChatLine::new(line, me)).collect()
    }

    /// How many videos the library holds, or how far its scan is, in words.
    pub fn library(&self) -> String {
        self.library_status().phrase()
    }

    /// Whether the library is being scanned, which can be stopped then.
    pub fn scanning(&self) -> bool {
        matches!(self.library_status(), LibraryStatus::Scanning(_))
    }

    pub fn can_undo(&self) -> bool {
        self.0.playlist_steps.undo
    }

    pub fn can_redo(&self) -> bool {
        self.0.playlist_steps.redo
    }

    pub fn sharing(&self) -> bool {
        self.0.video_share
    }

    /// That the user shares the playing video, in words, while they do.
    pub fn sharing_note(&self) -> Option<Said> {
        sharing_note(self.0.video_share).map(|(note, tone)| Said::new(note, tone))
    }

    /// Whether the playing video can be shared.
    pub fn can_share(&self) -> bool {
        let playing = self.0.playing_video.as_ref();
        can_share_video(self.0.offered, playing, &self.0.file_database)
    }

    /// Whether the playing video can be streamed from another user.
    pub fn can_stream(&self) -> bool {
        can_stream_from_user(self.0.offered, &self.rows(), &self.user_rows())
    }

    /// Whether `action` is offered here: what the platform cannot do is
    /// offered nowhere.
    pub fn offers(&self, action: Action) -> bool {
        self.0.offered.contains(action)
    }

    pub fn settings(&self) -> Settings {
        let config = &self.0.config;
        Settings {
            username: config.username.to_string(),
            room: config.room.to_string(),
            password: config.password.clone(),
            relay: config.relay.clone(),
            port: config.port,
            join_on_start: config.auto_connect,
            keep_sharing: config.auto_share,
            folders: config.media_dirs.clone(),
        }
    }
}

/// One look at what niketsu shows, which knows what it has seen.
#[cfg(uniffi)]
#[derive(uniffi::Object)]
pub struct Watch(Mutex<watch::Receiver<UiState>>);

#[cfg(uniffi)]
impl Watch {
    pub(crate) fn new(mut state: watch::Receiver<UiState>) -> Self {
        // what is shown now is the first it gives
        state.mark_changed();
        Self(Mutex::new(state))
    }
}

#[cfg(uniffi)]
#[uniffi::export]
impl Watch {
    /// What is shown now, the first time, and then the next state as soon as
    /// there is one this has not given. What changed while nobody asked is
    /// in it. Nothing once niketsu has stopped.
    pub async fn next(&self) -> Option<Arc<State>> {
        let mut state = self.0.lock().await;
        state.changed().await.ok()?;
        let shown = state.borrow_and_update().clone();
        Some(Arc::new(State(shown)))
    }
}
