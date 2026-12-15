#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use niketsu_core::config::Config;
use niketsu_core::file_database::{FileEntry, FileStore};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::room::{History, UserList};
use niketsu_core::ui::{
    MessageLevel, MessageSource, PlayerMessageInner, PlaylistStep, RoomStatus, UiModel, UiState,
    UserInterfaceEvent, channel,
};
use niketsu_core::user::UserStatus;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;
use tracing::info;

/// The room the mock's user hosts, and the others join one by one.
const ROOM: &str = "mock";

/// A core that makes up a room. What it shows is all the state it has.
pub struct CoreMock {
    ui: watch::Sender<UiState>,
    events: UnboundedReceiver<UserInterfaceEvent>,
    history: History,
}

impl CoreMock {
    pub fn new(config: &Config) -> (Self, UiModel) {
        let (model, ui, events) = channel(config);
        ui.send_modify(|ui| {
            ui.user.name = "ThisUser".into();
            let me = UserStatus {
                hosts: true,
                ..ui.user.clone()
            };
            ui.user_list = Arc::new(UserList::new(ROOM.into(), [me]));
            ui.room_status = RoomStatus::InRoom {
                name: ROOM.into(),
                hosting: true,
            };
        });
        let history = History::default();
        let core = Self {
            ui,
            events,
            history,
        };
        (core, model)
    }

    /// Runs until the front end is gone.
    pub async fn run(mut self) {
        let mut seconds = tokio::time::interval(Duration::from_secs(1));
        let mut i = 0;
        loop {
            tokio::select! {
                event = self.events.recv() => match event {
                    Some(event) => self.receive_event(event),
                    None => return,
                },
                _ = seconds.tick() => {
                    self.ui.send_modify(|ui| Self::pass_second(ui, i));
                    self.record_playlist();
                    i += 1;
                }
            }
        }
    }

    fn receive_event(&mut self, event: UserInterfaceEvent) {
        info!(?event, "Received Event from UI");
        match event {
            UserInterfaceEvent::PlaylistChange(change) => {
                self.ui
                    .send_modify(|ui| change.apply(Arc::make_mut(&mut ui.playlist)));
                self.record_playlist();
            }
            UserInterfaceEvent::PlaylistStep(step) => {
                let stepped = match step {
                    PlaylistStep::Undo => self.history.undo(),
                    PlaylistStep::Redo => self.history.redo(),
                };
                if let Some(playlist) = stepped.cloned() {
                    let steps = self.history.steps();
                    self.ui.send_modify(|ui| {
                        ui.playlist = Arc::new(playlist);
                        ui.playlist_steps = steps;
                    });
                }
            }
            UserInterfaceEvent::VideoChange(change) => self
                .ui
                .send_modify(|ui| ui.playing_video = Some(change.video)),
            UserInterfaceEvent::Join(join) => self.change_me(|me| me.name = join.username),
            UserInterfaceEvent::ReadyToggle(_) => self.change_me(|me| me.ready = !me.ready),
            UserInterfaceEvent::UserMessage(written) => self.ui.send_modify(|ui| {
                let me = MessageSource::UserMessage(ui.user.name.clone());
                say(ui, me, &written.message);
                let other = MessageSource::UserMessage(arcstr::literal!("SomeUser"));
                say(ui, other, &written.message);
            }),
            _ => {}
        }
    }

    /// This user is renamed or set ready: their row of the room as well.
    fn change_me(&mut self, change: impl FnOnce(&mut UserStatus)) {
        self.ui.send_modify(|ui| {
            let former = ui.user.name.clone();
            change(&mut ui.user);
            let me = UserStatus {
                hosts: true,
                ..ui.user.clone()
            };
            let others = ui.user_list.iter().filter(|user| user.name != former);
            let users: Vec<_> = others.cloned().chain([me]).collect();
            ui.user_list = Arc::new(UserList::new(ROOM.into(), users));
        });
    }

    fn record_playlist(&mut self) {
        self.history.record(&self.ui.borrow().playlist);
        let steps = self.history.steps();
        self.ui.send_modify(|ui| ui.playlist_steps = steps);
    }

    /// Something of everything changes in a second: the library is
    /// scanned, a video is found and added, someone writes, and now and then
    /// a user joins.
    fn pass_second(ui: &mut UiState, i: usize) {
        ui.file_database_status = (ui.file_database_status + 0.35) % 1.0;
        let name = format!("file{i}.mkv");
        let found = FileEntry::new(name.clone(), PathBuf::from(format!("/folder/{name}")), None);
        let files = ui.file_database.iter().cloned().chain([found]);
        ui.file_database = Arc::new(FileStore::from_iter(files));
        Playlist::push(Arc::make_mut(&mut ui.playlist), Video::from(name.as_str()));
        if i.is_multiple_of(10) || i.is_multiple_of(15) {
            Arc::make_mut(&mut ui.user_list).insert(UserStatus {
                name: arcstr::format!("User{i}"),
                ready: i.is_multiple_of(2),
                ..Default::default()
            });
        }
        let other = MessageSource::UserMessage(arcstr::literal!("ExternalUser"));
        say(ui, other, "Message");
    }
}

fn say(ui: &mut UiState, source: MessageSource, message: &str) {
    let line = PlayerMessageInner {
        message: message.to_string(),
        source,
        level: MessageLevel::Normal,
        timestamp: Local::now(),
    };
    ui.say(line.into());
}

fn main() {}
