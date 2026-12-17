//! The room as this core takes part in it. The core always has a
//! [`RoomState`], in one of two roles. As the room's authority it decides
//! what the room agrees on: every user, its own included, asks for a change
//! with an [`Intent`], which the authority applies to the state and
//! publishes. As a follower it takes the state its host publishes. In both
//! roles the player and the UI are brought in line with the state by the
//! same [`CoreModel::follow`].

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use arcstr::ArcStr;
use multiaddr::PeerId;
use n0_future::time::Instant;
use tracing::{debug, warn};

use crate::CoreModel;
use crate::chunk::SharedFile;
use crate::communicator::{Intent, PlaylistHistoryMsg, RoomStateMsg};
use crate::player::Source;
use crate::player::offset::{ALIGNMENT, Offset};
use crate::playlist::{Playlist, Video, VideoInner};
use crate::sync::ClientSync;
use crate::ui::{PlayerMessage, RoomStatus, set};
use crate::user::{User, UserStatus};

mod history;
mod state;
mod users;

pub use history::{History, HistorySteps, PLAYLIST_CHANGES_KEPT};
pub use state::{RoomState, Timeline};
pub use users::NameSuffixes;

pub type RoomName = ArcStr;

/// The room's users as the UI shows them, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserList {
    room: RoomName,
    list: BTreeMap<ArcStr, UserStatus>,
}

impl UserList {
    /// The users of `room`.
    pub fn new(room: RoomName, users: impl IntoIterator<Item = UserStatus>) -> Self {
        let by_name = |user: UserStatus| (user.name.clone(), user);
        Self {
            room,
            list: users.into_iter().map(by_name).collect(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &UserStatus> {
        self.list.values()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn get_room_name(&self) -> &RoomName {
        &self.room
    }

    pub fn insert(&mut self, user: UserStatus) {
        self.list.insert(user.name.clone(), user);
    }

    /// The `users` of `room` as the UI shows them. The user at `host` is
    /// the one who hosts, and an offer shows while it is one of the
    /// selected `video`.
    pub(crate) fn shown(
        room: RoomName,
        users: &BTreeMap<PeerId, User>,
        host: Option<PeerId>,
        video: Option<&Video>,
    ) -> Self {
        let shown = |(peer, user): (&PeerId, &User)| UserStatus {
            name: user.name.clone(),
            ready: user.ready,
            hosts: host == Some(*peer),
            offers: video.and_then(|video| user.offer_of(video)).cloned(),
        };
        Self::new(room, users.iter().map(shown))
    }
}

/// Whose word the room's state is.
#[derive(Debug, Clone)]
pub enum Role {
    /// This core decides its room's state: it hosts the room, or it is in
    /// none and is a room of one.
    Authority(Authority),
    /// This core takes the state the room's `host` publishes.
    Follower { host: PeerId, sync: ClientSync },
}

impl Role {
    /// The role of a core whose session with `host` began.
    pub(crate) fn following(host: PeerId) -> Self {
        let sync = ClientSync::default();
        Self::Follower { host, sync }
    }

    /// A follower of some host, for a test that asks only what a follower
    /// does.
    #[cfg(test)]
    pub(crate) fn follower() -> Self {
        let host = PeerId::from_bytes(&[0x00, 4, 9, 9, 9, 9]);
        Self::following(host.expect("an identity multihash"))
    }
}

/// What only the authority over a room keeps: whether its room has other
/// users to reach.
#[derive(Debug, Clone, Default)]
pub struct Authority {
    hosting: bool,
}

/// What this core's player was last told, or reported itself, and what was
/// last saved of the room. Following the room tells and saves only what
/// differs from this.
#[derive(Debug, Clone)]
pub struct Followed {
    /// The playlist and the selection the saved playlist holds.
    playlist: Playlist,
    video: Option<Video>,
    /// The video the player was last told to hold.
    pub(crate) player: Option<Video>,
    /// What the player plays that video from. Without one the player holds
    /// nothing.
    pub(crate) source: Option<Source>,
    /// Whether the player has finished loading its video. Until then it has
    /// no position to bring in line.
    pub(crate) loaded: bool,
    pub(crate) speed: f64,
    /// The jumps of the timeline the player's position was last brought in
    /// line with.
    pub(crate) jumps: Option<u64>,
    /// How far the player has been from the room while both played on.
    offset: Offset,
}

impl Default for Followed {
    fn default() -> Self {
        Self {
            playlist: Playlist::default(),
            video: None,
            player: None,
            source: None,
            loaded: false,
            speed: 1.0,
            jumps: None,
            offset: Offset::default(),
        }
    }
}

impl CoreModel {
    pub fn is_host(&self) -> bool {
        matches!(&self.role, Role::Authority(authority) if authority.hosting)
    }

    /// The peer that hosts this core's room: its own when it hosts, and
    /// nobody's when it is in no room.
    pub(crate) fn host(&self) -> Option<PeerId> {
        match &self.role {
            Role::Authority(authority) => authority.hosting.then(|| self.me()),
            Role::Follower { host, .. } => Some(*host),
        }
    }

    fn is_authority(&self) -> bool {
        matches!(self.role, Role::Authority(_))
    }

    /// The name this core's user goes by: the one they chose, or the one
    /// the room gave them.
    pub fn name(&self) -> ArcStr {
        let chosen = || self.config.username.clone();
        self.given_name.clone().unwrap_or_else(chosen)
    }

    /// This core's own peer id, under which the room knows its user.
    pub(crate) fn me(&self) -> PeerId {
        self.communicator.peer()
    }

    /// A session with the configured room began, which `host` hosts: this
    /// core, if that is its own peer, and else the peer it follows.
    ///
    /// A host that already followed this room keeps the state it has —
    /// playlist, selection and position — so a lost host does not interrupt
    /// playback. Otherwise the room starts from its saved playlist, which
    /// the host's chat tells as the room's own changes. Nobody else is in
    /// the room yet: a peer is in it from its first status on.
    pub(crate) fn connected(&mut self, host: PeerId) {
        let now = Instant::now();
        let hosting = host == self.me();
        let room = self.config.room.clone();
        let followed = self.state.room.as_ref() == Some(&room);
        self.show_room_status(RoomStatus::InRoom {
            name: room.clone(),
            hosting,
        });
        self.show_room_failure(None);
        self.state.room = Some(room);
        // the first position of a session is taken exactly
        self.followed.jumps = None;
        if !hosting {
            self.role = Role::following(host);
            // the host knows this user and its offer from the status
            return self.publish_status();
        }
        self.role = Role::Authority(Authority { hosting: true });
        self.alone();
        if !followed {
            self.restore_saved(now);
        }
        self.follow(now);
        self.publish_room(now);
    }

    /// This core is in no room, and so the authority over the state it has.
    pub(crate) fn disconnected(&mut self) {
        self.show_room_status(RoomStatus::NotInRoom);
        if self.is_authority() && !self.is_host() {
            return;
        }
        self.role = Role::Authority(Authority::default());
        self.alone();
        self.follow(Instant::now());
    }

    /// The room starts from the playlist and selection saved for it, or
    /// empty.
    fn restore_saved(&mut self, now: Instant) {
        let room = self.state.room.as_ref();
        let saved = room.and_then(|room| self.storage.latest_playlist(room));
        let restored = saved.is_some();
        let saved = saved.unwrap_or_default();
        let video = saved.get_current_video();
        self.state.playlist = saved.get_playlist();
        self.state.history.restart(self.state.playlist.clone());
        self.state.select(video.clone(), Duration::ZERO, now);
        if restored {
            self.show_action(Intent::Playlist(self.state.playlist.clone()));
        }
        if video.is_some() {
            let position = Duration::ZERO;
            self.show_action(Intent::Select { video, position });
        }
    }

    /// A line in this core's own chat for what it did on the room's behalf.
    fn show_action(&mut self, intent: Intent) {
        if let Some(line) = self.state.line(self.me(), &intent) {
            self.tell(line.into());
        }
    }

    /// Nobody but this core's own user is in the room.
    fn alone(&mut self) {
        self.state.users = BTreeMap::from([(self.me(), self.own_user())]);
    }

    /// The host drops a peer whose room stream ended.
    pub(crate) fn peer_left(&mut self, peer: PeerId) {
        if !self.is_authority() || self.state.users.remove(&peer).is_none() {
            return debug!(%peer, "disconnected peer was not in this core's room");
        }
        let now = Instant::now();
        self.follow(now);
        self.publish_room(now);
    }

    /// Asks the room for what this core's user did. The authority handles
    /// it like a peer's intent. A follower sends it to its host and leaves
    /// its state and player alone: what the user did in the player or the
    /// UI is shown there already, and the rest comes with the first state
    /// the host publishes after it handled the intent.
    pub fn request(&mut self, intent: Intent) {
        if let Role::Follower { sync, .. } = &mut self.role {
            sync.sent += 1;
            return self.communicator.send(intent.into());
        }
        self.handle_intent(self.me(), intent);
    }

    /// What the room's playlist can step to along its history: for a
    /// follower, what its host said, whose history may be the longer.
    pub(crate) fn history_steps(&self) -> HistorySteps {
        match &self.role {
            Role::Follower { sync, .. } => sync.steps,
            Role::Authority(_) => self.state.history.steps(),
        }
    }

    /// Announces our own status.
    pub fn publish_status(&mut self) {
        let user = self.own_user();
        self.request(Intent::Status(user));
    }

    /// This core's user as the room is to know it. What this peer offers is
    /// read from the video provider's route, which the communicator answers
    /// file requests from.
    fn own_user(&self) -> User {
        let player = self.followed.player.clone();
        let handled = match &self.role {
            Role::Follower { sync, .. } => sync.sent,
            Role::Authority(_) => self.state.users.get(&self.me()).map_or(0, |me| me.handled),
        };
        User {
            name: self.name(),
            ready: self.ready,
            loaded: player.filter(|_| self.followed.loaded),
            offers: self.video_provider.offered(),
            handled,
        }
    }

    /// The peers the room shows offering `video`, with their file.
    pub(crate) fn providers_of(&self, video: &Video) -> Vec<(PeerId, SharedFile)> {
        let offer = |(peer, user): (&PeerId, &User)| Some((*peer, user.offer_of(video)?.clone()));
        self.state.users.iter().filter_map(offer).collect()
    }

    /// The authority handles what the user at `peer` asks of the room, and
    /// publishes the outcome.
    ///
    /// It tells the room's chat what it did. This is the only source of the
    /// room's lines: the authority shows each line itself, and every
    /// client shows it when it arrives. A chat line is the exception, which
    /// its author's chat shows from the moment it was written.
    pub(crate) fn handle_intent(&mut self, peer: PeerId, intent: Intent) {
        if !self.is_authority() {
            return warn!(?intent, "received an intent while following a host");
        }
        let now = Instant::now();
        let me = self.me();
        let hosting = self.is_host();
        for line in self.state.apply(peer, intent, now) {
            if line.author() != Some(me) {
                self.tell(line.clone().into());
            }
            if hosting {
                self.communicator.send(line.into());
            }
        }
        self.follow(now);
        self.publish_room(now);
    }

    /// A follower takes the state its host published, unless the host
    /// published it before it handled what this core's user asked.
    pub(crate) fn take_room_state(&mut self, mut msg: RoomStateMsg) {
        let me = self.me();
        let Role::Follower { sync, .. } = &mut self.role else {
            return warn!("received a room state as the room's authority");
        };
        if let Some(playlist) = msg.playlist.take() {
            sync.playlist = playlist;
        }
        // the history is kept also from a state that is not taken, as the
        // playlist is; a host that keeps none leaves nothing to step to
        match msg.history {
            Some(PlaylistHistoryMsg { number, steps }) => {
                sync.steps = steps;
                match std::mem::replace(&mut sync.seeded, true) {
                    true => self.state.history.follow(number, &sync.playlist),
                    false => self.state.history = History::seeded(number, sync.playlist.clone()),
                }
            }
            None => {
                sync.steps = HistorySteps::default();
                sync.seeded = false;
                self.state.history = History::new(sync.playlist.clone());
            }
        }
        if !sync.admits(msg.users.get(&me)) {
            return debug!(
                sent = sync.sent,
                "ignoring a room state from before our intents"
            );
        }
        sync.taken = sync.sent;
        let now = Instant::now();
        let position = sync.host_position(msg.position, msg.paused);
        if self.state.playlist != sync.playlist {
            self.state.playlist = sync.playlist.clone();
        }
        self.state.video = msg.video;
        self.state.timeline = Timeline::at(position, msg.paused, msg.speed, msg.jumps, now);
        self.state.users = msg.users;
        self.follow(now);
    }

    /// Brings the UI, the player and what this core shares in line with
    /// the room's state.
    pub(crate) fn follow(&mut self, now: Instant) {
        // before anything below asks the room for something, which the host
        // has not answered then
        self.show_room();
        let playlist_changed = self.followed.playlist != self.state.playlist;
        let video_changed = self.followed.video != self.state.video;
        if playlist_changed {
            self.followed.playlist = self.state.playlist.clone();
        }
        if self.followed.player != self.state.video {
            self.load(now);
        }
        if video_changed {
            self.followed.video = self.state.video.clone();
            // what this core shares is a file of the selected video
            let video = self.state.video.clone();
            self.reshare_or_stop(video.as_ref());
        }
        if playlist_changed || video_changed {
            self.save_playlist();
        }
        self.follow_playback(now);
        self.take_given_name();
    }

    /// The user is shown the room as its state has it. While the host has
    /// not answered what they asked for last, they go on seeing the
    /// playlist and the video as they changed them themselves.
    fn show_room(&self) {
        let answered = match &self.role {
            Role::Follower { sync, .. } => sync.answered(),
            Role::Authority(_) => true,
        };
        let steps = self.history_steps();
        let users = Arc::new(self.user_list());
        self.ui.send_if_modified(|ui| {
            let mut changed = set(&mut ui.playlist_steps, steps);
            changed |= set(&mut ui.user_list, users);
            if answered {
                changed |= set(&mut ui.playing_video, self.state.video.clone());
                if *ui.playlist != self.state.playlist {
                    ui.playlist = Arc::new(self.state.playlist.clone());
                    changed = true;
                }
            }
            changed
        });
    }

    pub(crate) fn show_room_status(&self, status: RoomStatus) {
        self.ui
            .send_if_modified(|ui| set(&mut ui.room_status, status));
    }

    /// Shows why this core is in no room, or that nothing is known to keep
    /// it out of one.
    pub(crate) fn show_room_failure(&self, why: Option<String>) {
        self.ui
            .send_if_modified(|ui| set(&mut ui.room_failure, why));
    }

    /// This core's user goes by the name the room knows it by, which is
    /// another than the one it asked for when another user goes by that.
    /// The config keeps the name the user chose.
    fn take_given_name(&mut self) {
        let Some(user) = self.state.users.get(&self.me()) else {
            return;
        };
        if user.name == self.name() {
            return;
        }
        let name = user.name.clone();
        self.given_name = Some(name.clone()).filter(|name| *name != self.config.username);
        self.show_user();
        self.tell(PlayerMessage::renamed(&name));
    }

    /// The player loads the selected video where the room is in it, from
    /// where this core finds it.
    fn load(&mut self, now: Instant) {
        let source = self.state.video.as_ref().and_then(|video| self.find(video));
        self.play(source, now);
    }

    /// The player plays the selected video from `source` where the room is
    /// in it, or holds nothing. A stream is one of these sources, so it
    /// ends when the player is given anything else.
    pub(crate) fn play(&mut self, source: Option<Source>, now: Instant) {
        match source.clone() {
            Some(source) => {
                let position = self.state.timeline.position_at(now);
                self.player.load(source, position);
            }
            None => self.player.unload(),
        }
        self.followed.player = self.state.video.clone();
        self.followed.source = source;
        self.followed.loaded = false;
    }

    /// Where this core has `video` itself: a URL is its own source, a file
    /// is one the file database knows.
    fn find(&self, video: &Video) -> Option<Source> {
        match &**video {
            VideoInner::Url(url) => Some(Source::Url(url.to_string())),
            VideoInner::File(name) => {
                let file = self.database.find_file(name)?;
                Some(Source::File(file.location().clone()))
            }
        }
    }

    /// The file database's files changed. A selected video the player had
    /// nothing to play from is loaded if it is among them.
    pub(crate) fn files_changed(&mut self) {
        if self.followed.source.is_some() {
            return;
        }
        let source = self.state.video.as_ref().and_then(|video| self.find(video));
        if source.is_some() {
            self.play(source, Instant::now());
        }
    }

    /// Brings the player's speed, play state and position in line with the
    /// room's timeline. A position the room jumped to and one the room is
    /// paused at are taken exactly; while the room plays on, the player
    /// is judged by its offset over a few seconds. A player without a
    /// position is brought in line once it has one.
    fn follow_playback(&mut self, now: Instant) {
        let timeline = self.state.timeline;
        if self.followed.speed != timeline.speed() {
            self.followed.speed = timeline.speed();
            self.player.set_speed(timeline.speed());
        }
        match (self.player.is_paused(), timeline.paused()) {
            (Some(true), false) => self.player.start(),
            (Some(false), true) => self.player.pause(),
            _ => {}
        }
        let at = match self.followed.loaded {
            true => self.player.get_position(),
            false => None,
        };
        let Some(at) = at else {
            return self.followed.offset.restart();
        };
        let room = timeline.position_at(now);
        let jumped = self.followed.jumps.replace(timeline.jumps()) != Some(timeline.jumps());
        let off = match jumped || timeline.paused() {
            true => at.abs_diff(room) > ALIGNMENT,
            false => self
                .followed
                .offset
                .measure(at, room, timeline.speed(), now),
        };
        if off {
            debug!(?at, ?room, "putting the player where the room is");
            self.player.set_position(room);
        }
        if off || jumped || timeline.paused() {
            self.followed.offset.restart();
        }
    }

    /// The authority's heartbeat: its own player follows the room's clock
    /// like everyone's, and the room is told where that clock is.
    pub(crate) fn heartbeat(&mut self) {
        if !self.is_authority() {
            return;
        }
        let now = Instant::now();
        self.follow(now);
        self.publish_room(now);
    }

    /// The host publishes the room as it is at `now`.
    fn publish_room(&mut self, now: Instant) {
        if !self.is_host() {
            return;
        }
        let timeline = &self.state.timeline;
        let state = RoomStateMsg {
            jumps: timeline.jumps(),
            playlist: Some(self.state.playlist.clone()),
            history: Some(PlaylistHistoryMsg {
                number: self.state.history.number(),
                steps: self.state.history.steps(),
            }),
            video: self.state.video.clone(),
            position: timeline.position_at(now),
            paused: timeline.paused(),
            speed: timeline.speed(),
            users: self.state.users.clone(),
        };
        self.communicator.send(state.into());
    }

    /// The users as the UI shows them.
    fn user_list(&self) -> UserList {
        let room = self.state.room.clone().unwrap_or_default();
        let video = self.state.video.as_ref();
        UserList::shown(room, &self.state.users, self.host(), video)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn peer(n: u8) -> PeerId {
        PeerId::from_bytes(&[0x00, 4, n, n, n, n]).unwrap()
    }

    fn user(name: &str, ready: bool, offers: Option<&str>) -> User {
        let offers = offers.map(|name| SharedFile {
            name: name.into(),
            size: 1,
        });
        User {
            name: name.into(),
            ready,
            offers,
            ..Default::default()
        }
    }

    /// A room of alice, bob who offers ep1, and carol who offers ep2.
    fn users() -> BTreeMap<PeerId, User> {
        BTreeMap::from([
            (peer(1), user("alice", false, None)),
            (peer(2), user("bob", true, Some("ep1"))),
            (peer(3), user("carol", false, Some("ep2"))),
        ])
    }

    /// The names of the users `list` shows as the room's host.
    fn hosts(list: &UserList) -> Vec<&str> {
        let host = list.iter().filter(|user| user.hosts);
        host.map(|user| user.name.as_str()).collect()
    }

    #[test]
    fn the_user_list_marks_the_user_at_the_hosts_peer_and_nobody_else() {
        for (host, name) in [(peer(1), "alice"), (peer(2), "bob"), (peer(3), "carol")] {
            let list = UserList::shown("lounge".into(), &users(), Some(host), None);
            assert_eq!(hosts(&list), [name]);
        }
    }

    #[test]
    fn the_user_list_marks_nobody_without_a_host() {
        let list = UserList::shown("lounge".into(), &users(), None, None);
        assert!(hosts(&list).is_empty());
    }

    #[test]
    fn the_user_list_marks_nobody_while_the_host_is_not_among_the_users() {
        let list = UserList::shown("lounge".into(), &users(), Some(peer(4)), None);
        assert!(hosts(&list).is_empty());
    }

    #[test]
    fn the_user_list_shows_every_user_by_name_and_ready_state_in_its_room() {
        let list = UserList::shown("lounge".into(), &users(), Some(peer(1)), None);
        assert_eq!(list.get_room_name(), "lounge");
        let shown: Vec<(&str, bool)> = list
            .iter()
            .map(|user| (user.name.as_str(), user.ready))
            .collect();
        assert_eq!(shown, [("alice", false), ("bob", true), ("carol", false)]);
    }

    #[test]
    fn the_user_list_shows_an_offer_while_it_is_one_of_the_selected_video() {
        let offering = |video: Option<&str>| -> Vec<String> {
            let video = video.map(Video::from);
            let list = UserList::shown("lounge".into(), &users(), None, video.as_ref());
            let offering = list.iter().filter(|user| user.offers.is_some());
            offering.map(|user| user.name.to_string()).collect()
        };
        assert_eq!(offering(Some("ep1")), ["bob"]);
        assert_eq!(offering(Some("ep2")), ["carol"]);
        assert!(offering(Some("ep3")).is_empty());
        assert!(offering(None).is_empty());
    }

    #[test]
    fn test_len() {
        let mut user_list = UserList::default();

        user_list.insert(UserStatus {
            name: "User1".into(),
            ..Default::default()
        });
        user_list.insert(UserStatus {
            name: "User2".into(),
            ..Default::default()
        });

        assert_eq!(user_list.len(), 2);
    }

    #[test]
    fn test_is_empty() {
        let mut room_list = UserList::default();

        // Initially, the room list should be empty
        assert!(room_list.is_empty());

        // Add a room to make it non-empty
        room_list.insert(UserStatus {
            name: "User".into(),
            ..Default::default()
        });

        // Now, it should not be empty
        assert!(!room_list.is_empty());
    }
}
