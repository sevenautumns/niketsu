#![allow(dead_code)]

use std::path::PathBuf;
use std::time::Duration;

use chrono::Local;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::UserList;
use niketsu_core::ui::{
    MessageLevel, MessageSource, PlayerMessageInner, RoomStatus, UserChange, UserInterfaceEvent,
    UserInterfaceTrait,
};
use niketsu_core::user::UserStatus;
use tracing::info;

/// The room the mock's user hosts, and the others join one by one.
const ROOM: &str = "mock";

pub struct CoreMock<T: UserInterfaceTrait> {
    ui: T,
    file_database_status: f32,
    file_database: FileStore,
    playlist: Playlist,
    user_list: UserList,
    user_change: UserChange,
}

impl<T: UserInterfaceTrait> CoreMock<T> {
    pub fn new(ui: T) -> Self {
        let me = UserStatus {
            name: "ThisUser".into(),
            hosts: true,
            ..Default::default()
        };
        Self {
            ui,
            file_database_status: 0.0,
            file_database: FileStore::default(),
            playlist: Default::default(),
            user_list: UserList::new(ROOM.into(), [me]),
            user_change: UserChange {
                name: arcstr::literal!("ThisUser"),
                ready: false,
            },
        }
    }

    pub async fn run(mut self) {
        self.ui.room_status(RoomStatus::InRoom {
            name: ROOM.into(),
            hosting: true,
        });
        let mut i = 0;
        loop {
            tokio::select! {
                event = self.ui.event() => self.receive_event(event),
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    self.change_inner(i);
                    self.send_changes();
                }
            }
            i += 1;
        }
    }

    fn receive_event(&mut self, event: UserInterfaceEvent) {
        info!(?event, "Received Event from UI");
        match event {
            UserInterfaceEvent::PlaylistChange(p) => {
                self.playlist = p.playlist;
            }
            UserInterfaceEvent::Join(join) => self.user_change.name = join.username,
            UserInterfaceEvent::UserChange(u) => {
                self.user_change.name = u.name;
                self.user_change.ready = u.ready;
            }
            UserInterfaceEvent::UserMessage(m) => self.ui.player_message(
                PlayerMessageInner {
                    message: m.message,
                    source: MessageSource::UserMessage(arcstr::literal!("SomeUser")),
                    level: MessageLevel::Normal,
                    timestamp: Local::now(),
                }
                .into(),
            ),
            _ => {}
        }
    }

    fn send_changes(&mut self) {
        self.ui.file_database_status(self.file_database_status);
        self.ui.file_database(self.file_database.clone());
        self.ui.playlist(self.playlist.clone());
        self.ui.user_list(self.user_list.clone());
        self.ui.user_update(self.user_change.clone());
        self.send_player_message();
    }

    fn send_player_message(&mut self) {
        let msg = PlayerMessageInner {
            message: "Message".to_string(),
            source: MessageSource::UserMessage(arcstr::literal!("ExternalUser")),
            level: MessageLevel::Normal,
            timestamp: Local::now(),
        }
        .into();
        self.ui.player_message(msg);
    }

    fn change_inner(&mut self, i: usize) {
        self.change_file_data_base_status();
        self.change_file_database(i);
        self.change_playlist(i);
        if i.is_multiple_of(10) || i.is_multiple_of(15) {
            self.change_user_list(i)
        }
    }

    fn change_file_data_base_status(&mut self) {
        self.file_database_status += 0.35;
        self.file_database_status %= 1.0;
    }

    fn change_file_database(&mut self, i: usize) {
        let iter = self
            .file_database
            .iter()
            .cloned()
            .chain(std::iter::once(FileEntry::new(
                format!("file{i}"),
                PathBuf::from(format!("/folder/file{i}")),
                None,
            )));
        self.file_database = FileStore::from_iter(iter);
    }

    fn change_playlist(&mut self, i: usize) {
        self.playlist.push(Video::from(format!("file{i}").as_str()));
    }

    fn change_user_list(&mut self, i: usize) {
        let ready = i.is_multiple_of(2);
        let user = UserStatus {
            name: arcstr::format!("User{i}"),
            ready,
            ..Default::default()
        };
        self.user_list.insert(user);
    }
}

fn main() {}
