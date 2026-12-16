//! The messages themselves: what each one carries, and how those that
//! travel between peers look on the wire.

use std::collections::BTreeMap;
use std::time::Duration;

use arcstr::ArcStr;
use multiaddr::PeerId;
use serde::{Deserialize, Serialize};

use crate::playlist::{Playlist, Video};
use crate::room::HistorySteps;
use crate::user::User;

/// A session with the room began, which `host` hosts: this core's own
/// peer, or the peer whose room stream this core opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectedMsg {
    pub host: PeerId,
}

/// A member's room stream to the host ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerDisconnectedMsg {
    pub peer: PeerId,
}

/// What a peer asked the host for.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerIntentMsg {
    pub peer: PeerId,
    pub intent: Intent,
}

/// One measured round trip to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostRoundTripMsg {
    pub rtt: Duration,
}

/// Everything the room agrees on, as the host publishes it.
///
/// `position` is where the room is at the moment the state is sent. Each
/// user's `handled` tells that user whether the state is the outcome of
/// what it asked.
///
/// The playlist is too large to go with every heartbeat. The host's core
/// attaches it to every state, and the host's communicator leaves it out
/// for a member it has sent that playlist already.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomStateMsg {
    /// Bumped whenever the position jumps, by a seek or a selection. A
    /// follower sets such a position exactly; with any other its player is
    /// judged by the offset it keeps.
    pub jumps: u64,
    pub playlist: Option<Playlist>,
    /// Where the playlist is in the room's history of it. None from a host
    /// that keeps no history, as those of a version before it do: such a
    /// host cannot read an undo or a redo, so it is not asked for one.
    #[serde(default)]
    pub history: Option<PlaylistHistoryMsg>,
    pub video: Option<Video>,
    #[serde(with = "serde_millis")]
    pub position: Duration,
    pub paused: bool,
    pub speed: f64,
    /// Every user of the room, the host's own included, by peer id.
    pub users: BTreeMap<PeerId, User>,
}

/// Where the room's playlist is in its host's history of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistHistoryMsg {
    /// The number of the playlist. A follower keeps the playlists it was
    /// sent under their number, so that it can tell an undo or a redo from
    /// a change, and go on with the history if it becomes the host.
    pub number: u64,
    /// What the host can step to. A follower that joined late keeps a
    /// shorter history than its host, so it goes by these.
    pub steps: HistorySteps,
}

/// What a user wants of the room. The host decides and publishes the
/// outcome in its room state. Who asks is the peer the intent came from.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Intent {
    /// The user paused, and is not ready until they start again.
    Pause,
    /// The user's player waits for its cache to fill, and the room with
    /// it. The user stays as ready as before.
    CachePause,
    /// The user started playback, and is ready.
    Start,
    Speed(f64),
    Seek {
        video: Video,
        #[serde(with = "serde_millis")]
        position: Duration,
    },
    Select {
        video: Option<Video>,
        #[serde(with = "serde_millis")]
        position: Duration,
    },
    /// The user's player reached the end of this video. The room moves on
    /// to the video after it, unless it has moved on already.
    Ended(Video),
    Playlist(Playlist),
    /// The user sets the playlist back to how it was before its last
    /// change.
    UndoPlaylist,
    /// The user makes the change of the playlist that was undone again.
    RedoPlaylist,
    /// The user's own name and readiness, and what its player has loaded
    /// and offers. The user is in the room from its first status on.
    Status(User),
    /// A line the user wrote in the chat.
    Chat(String),
}

/// A line of the room's chat, which the host stamps with the name of the
/// user it is about.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineMsg {
    pub actor: ArcStr,
    pub message: String,
    pub kind: LineKind,
    /// Whether it says what the actor did to the playback. Not said by a
    /// host of a version before this, which sends no such field.
    #[serde(default)]
    pub playback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    /// What the host did on the actor's behalf. Everyone shows it when it
    /// arrives, the actor included.
    Action,
    /// What the actor wrote. Its author's chat shows it from the moment it
    /// was written, so the line goes to everyone else.
    Chat { author: PeerId },
}

impl LineMsg {
    /// The peer whose chat shows this line already.
    pub fn author(&self) -> Option<PeerId> {
        match self.kind {
            LineKind::Chat { author } => Some(author),
            LineKind::Action => None,
        }
    }
}

/// This core is in no room: its session ended, or a connection attempt
/// failed, for `reason`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisconnectedMsg {
    pub reason: String,
}
