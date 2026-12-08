//! The window of the iced front end on a fixed scene, the one of the TUI's
//! snapshots: no mpv, no relay, and nothing changes unless you change it.
//! For looking at a state of the window, or taking a picture of it.
//!
//! `SCENE` picks the state:
//!
//! - `room` (or nothing): in a room with two others, a video playing, one
//!   video not in the library, a chat line of every tone
//! - `sharing`: the same, sharing the playing video
//! - `stream`: the playing video is not in the library and carol shares it
//! - `alone`: in no room, the library 42 % scanned
//! - `start`: as niketsu starts without joining, the settings open
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use chrono::{Local, TimeZone};
use niketsu_core::chunk::SharedFile;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::UserList;
use niketsu_core::ui::{
    MessageLevel, MessageSource, PlayerMessage, PlayerMessageInner, RoomStatus, UserChange,
    UserInterfaceTrait,
};
use niketsu_core::user::UserStatus;
use niketsu_iced::IcedUI;

const ME: &str = "alice";
const ROOM: &str = "lounge";
const FIRST: &str = "Harbour Lights - 01.mkv";
const PLAYING: &str = "Harbour Lights - 02.mkv";
const THIRD: &str = "Harbour Lights - 03.mkv";
const ACCENTED: &str = "Señorita Ōkami - 01.mkv";
const LONG: &str = "The Extraordinarily Long Title of a Video That Does Not Fit Into One Row of the Playlist Pane - 01.mkv";
const URL: &str = "https://example.org/watch?v=harbour";
const NOT_IN_LIBRARY: &str = "Lost Reel.mkv";

fn user(name: &str, ready: bool) -> UserStatus {
    UserChange {
        name: name.into(),
        ready,
    }
    .into()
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

fn library() -> FileStore {
    let now = SystemTime::now();
    let video = |name: &str| {
        let path = PathBuf::from("/videos/shows").join(name);
        FileEntry::new(
            name.to_string(),
            path,
            Some(now - Duration::from_secs(3600)),
        )
    };
    FileStore::from_iter([FIRST, PLAYING, THIRD, ACCENTED, LONG, "Winter Garden.mkv"].map(video))
}

fn main() -> Result<()> {
    let scene = std::env::var("SCENE").unwrap_or_default();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let config = Config {
            username: ME.into(),
            room: ROOM.into(),
            password: "secret".into(),
            media_dirs: vec!["/videos/shows".into(), "/videos/films".into()],
            auto_connect: scene != "start",
            ..Default::default()
        };
        let (mut core, run) = IcedUI::create(config);
        core.user_update(UserChange { name: ME.into(), ready: false });
        if scene == "start" || scene == "alone" {
            core.user_list(UserList::new(Default::default(), [user(ME, false)]));
            core.file_database(library());
            core.file_database_status(if scene == "alone" { 0.42 } else { 1.0 });
        } else {
            use MessageLevel::*;
            use MessageSource::*;
            let mut carol = user("carol", false);
            if scene == "stream" {
                carol.offers = Some(SharedFile { name: NOT_IN_LIBRARY.into(), size: 1 });
            }
            core.user_list(UserList::new(ROOM.into(), [user(ME, false), user("bob", true), carol]));
            core.room_status(RoomStatus::InRoom { name: ROOM.into(), hosting: true });
            core.file_database(library());
            core.file_database_status(1.0);
            core.playlist(Playlist::from_iter([FIRST, PLAYING, THIRD, ACCENTED, LONG, URL, NOT_IN_LIBRARY]));
            let playing = if scene == "stream" { NOT_IN_LIBRARY } else { PLAYING };
            core.video_change(Some(Video::from(playing)));
            core.video_share(scene == "sharing");
            let lines = [
                (1, Room, Normal, "alice joined the room"),
                (7, UserMessage("bob".into()), Normal, "ready when you are"),
                (12, UserMessage(ME.into()), Normal, "one minute, getting tea"),
                (20, UserMessage("carol".into()), Normal, "I have only seen the first one, and that was years ago, so do not expect me to remember who anybody is or why they are on that boat"),
                (31, UserAction("bob".into()), Normal, "bob started playback"),
                (40, Internal, Success, "Library scan finished"),
                (44, Internal, Warn, "The relay took long to answer."),
                (52, Internal, Error, "Nobody in the room shares this video."),
            ];
            for (second, source, level, text) in lines {
                core.player_message(message(second, source, level, text));
            }
        }
        tokio::task::spawn(async move {
            loop {
                let _ = core.event().await;
            }
        });
        run.await
    })
}
