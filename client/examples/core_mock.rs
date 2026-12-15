#![allow(dead_code)]

use std::path::PathBuf;
use std::time::Duration;

use chrono::Local;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::{History, UserList};
use niketsu_core::ui::{
    MessageLevel, MessageSource, PlayerMessageInner, PlaylistStep, RoomStatus, UserChange,
    UserInterfaceEvent, UserInterfaceTrait,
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
    history: History,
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
            history: History::default(),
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
                self.history.record(&p.playlist);
                self.playlist = p.playlist;
            }
            UserInterfaceEvent::PlaylistStep(step) => {
                let stepped = match step {
                    PlaylistStep::Undo => self.history.undo(),
                    PlaylistStep::Redo => self.history.redo(),
                };
                if let Some(playlist) = stepped {
                    self.playlist = playlist.clone();
                }
                self.ui.playlist(self.playlist.clone());
            }
            UserInterfaceEvent::Join(join) => self.change_me(UserChange {
                name: join.username,
                ready: self.user_change.ready,
            }),
            UserInterfaceEvent::ReadyChange(change) => self.change_me(UserChange {
                name: self.user_change.name.clone(),
                ready: change.ready,
            }),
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

    /// This user is renamed or set ready: their row of the room as well,
    /// which is the one under their former name.
    fn change_me(&mut self, change: UserChange) {
        let former = std::mem::replace(&mut self.user_change, change);
        let me = &self.user_change;
        let users = self
            .user_list
            .iter()
            .map(|user| match user.name == former.name {
                true => UserStatus {
                    name: me.name.clone(),
                    ready: me.ready,
                    ..user.clone()
                },
                false => user.clone(),
            });
        let room = self.user_list.get_room_name().clone();
        self.user_list = UserList::new(room, users.collect::<Vec<_>>());
    }

    fn send_changes(&mut self) {
        self.ui.file_database_status(self.file_database_status);
        self.ui.file_database(self.file_database.clone());
        self.ui.playlist(self.playlist.clone());
        self.ui.playlist_steps(self.history.steps());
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
                format!("file{i}.mkv"),
                PathBuf::from(format!("/folder/file{i}.mkv")),
                None,
            )));
        self.file_database = FileStore::from_iter(iter);
    }

    fn change_playlist(&mut self, i: usize) {
        self.playlist
            .push(Video::from(format!("file{i}.mkv").as_str()));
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
