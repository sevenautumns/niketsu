//! A scene that holds still, the one of the TUI's snapshots, for either
//! front end: the same room, users, playlist and chat in both, so the two
//! can be looked at and photographed side by side.
//!
//! `SCENE` picks the state:
//!
//! - `room` (or nothing): in a room with two others, a video playing, one
//!   video not in the library, a chat line of every tone
//! - `sharing`: the same, sharing the playing video
//! - `stream`: the playing video is not in the library and carol shares it
//! - `long`: as `room`, and last in the playlist a long name that is not in
//!   the library, and in the library a name too long for its search
//! - `alone`: in no room, the library 42 % scanned
//! - `start`: as niketsu starts without joining, the join form open
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{Local, TimeZone};
use niketsu::chunk::SharedFile;
use niketsu::config::Config;
use niketsu::file_database::{FileEntry, FileStore};
use niketsu::playlist::{Playlist, Video};
use niketsu::room::UserList;
use niketsu::ui::{
    MessageLevel, MessageSource, Offered, PlayerMessage, PlayerMessageInner, RoomStatus, UiModel,
    UiState, UserInterfaceEvent, channel,
};
use niketsu::user::UserStatus;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;

const ME: &str = "alice";
const ROOM: &str = "lounge";
const FIRST: &str = "Harbour Lights - 01.mkv";
const PLAYING: &str = "Harbour Lights - 02.mkv";
const THIRD: &str = "Harbour Lights - 03.mkv";
const ACCENTED: &str = "Señorita Ōkami - 01.mkv";
const LONG: &str = "The Extraordinarily Long Title of a Video That Does Not Fit Into One Row of the Playlist Pane - 01.mkv";
const URL: &str = "https://example.org/watch?v=harbour";
const NOT_IN_LIBRARY: &str = "Lost Reel.mkv";
const LONGEST: &str = "Harbour Lights - 04 - The Night the Ferry Did Not Come and Everyone Waited on the Pier Until Morning, Told Again From the Lighthouse Keeper's Side, Extended With the Scenes Cut From the Broadcast.mkv";
const LONG_NOT_IN_LIBRARY: &str = "The Extraordinarily Long Title of a Video That Nobody in This Room Has in Their Library - 02.mkv";

/// The state `SCENE` asks for.
pub fn picked() -> String {
    std::env::var("SCENE").unwrap_or_default()
}

/// The config of the scene's user, who joins on start in every scene but
/// `start`.
pub fn config(scene: &str) -> Config {
    Config {
        username: ME.into(),
        room: ROOM.into(),
        password: "secret".into(),
        media_dirs: vec!["/videos/shows".into(), "/videos/films".into()],
        auto_connect: scene != "start",
        ..Default::default()
    }
}

fn user(name: &str, ready: bool) -> UserStatus {
    UserStatus {
        name: name.into(),
        ready,
        ..Default::default()
    }
}

fn message(second: u32, source: MessageSource, level: MessageLevel, text: &str) -> PlayerMessage {
    let timestamp = Local
        .with_ymd_and_hms(2026, 1, 2, 20, 15, second)
        .single()
        .expect("once");
    PlayerMessageInner {
        message: text.to_string(),
        source,
        level,
        timestamp,
    }
    .into()
}

fn library(scene: &str) -> FileStore {
    let now = SystemTime::now();
    let video = |name: &str| {
        let path = PathBuf::from("/videos/shows").join(name);
        FileEntry::new(
            name.to_string(),
            path,
            Some(now - Duration::from_secs(3600)),
        )
    };
    let videos = [FIRST, PLAYING, THIRD, ACCENTED, LONG, "Winter Garden.mkv"];
    let longest = (scene == "long").then_some(LONGEST);
    FileStore::from_iter(videos.into_iter().chain(longest).map(video))
}

/// What a front end has of a core of the user of `scene` that has shown
/// nothing yet, and the ends of the channels that core would hold.
pub fn core(
    scene: &str,
) -> (
    UiModel,
    watch::Sender<UiState>,
    UnboundedReceiver<UserInterfaceEvent>,
) {
    channel(&config(scene), Offered::default())
}

/// Shows the state `scene` through `shown`, the way a core shows what
/// happens: as one change of what it showed before.
pub fn show(shown: &watch::Sender<UiState>, scene: &str) {
    shown.send_modify(|ui| fill(ui, scene));
}

fn fill(ui: &mut UiState, scene: &str) {
    ui.file_database = Arc::new(library(scene));
    if scene == "start" || scene == "alone" {
        ui.user_list = Arc::new(UserList::new(Default::default(), [user(ME, false)]));
        ui.file_database_status = if scene == "alone" { 0.42 } else { 1.0 };
        return;
    }
    use MessageLevel::*;
    use MessageSource::*;
    let mut carol = user("carol", false);
    if scene == "stream" {
        carol.offers = Some(SharedFile {
            name: NOT_IN_LIBRARY.into(),
            size: 1,
        });
    }
    let me = UserStatus {
        hosts: true,
        ..user(ME, false)
    };
    let users = [me, user("bob", true), carol];
    ui.user_list = Arc::new(UserList::new(ROOM.into(), users));
    ui.room_status = RoomStatus::InRoom {
        name: ROOM.into(),
        hosting: true,
    };
    ui.file_database_status = 1.0;
    let playlist = [FIRST, PLAYING, THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY];
    let long = (scene == "long").then_some(LONG_NOT_IN_LIBRARY);
    ui.playlist = Arc::new(Playlist::from_iter(playlist.into_iter().chain(long)));
    let playing = match scene {
        "stream" => NOT_IN_LIBRARY,
        _ => PLAYING,
    };
    ui.playing_video = Some(Video::from(playing));
    ui.video_share = scene == "sharing";
    let lines = [
        (1, Room, Normal, "alice joined the room"),
        (7, UserMessage("bob".into()), Normal, "ready when you are"),
        (
            12,
            UserMessage(ME.into()),
            Normal,
            "one minute, getting tea",
        ),
        (
            20,
            UserMessage("carol".into()),
            Normal,
            "I have only seen the first one, and that was years ago, so do not expect me to \
             remember who anybody is or why they are on that boat",
        ),
        (31, Playback("bob".into()), Normal, "bob started playback"),
        (40, Internal, Success, "Library scan finished"),
        (44, Internal, Warn, "The relay took long to answer."),
        (52, Internal, Error, "Nobody in the room shares this video."),
    ];
    for (second, source, level, text) in lines {
        ui.say(message(second, source, level, text));
    }
}
