use niketsu_core::communicator::*;
use niketsu_protocol::punch::{FromIntroducer, ToIntroducer};
use serde::{Deserialize, Serialize};

/// The room messages, each a frame on the stream between the host and a
/// member (see `p2p/stream`). File sharing has its own protocol (see
/// `p2p/file_share`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type")]
#[serde(rename_all = "camelCase")]
pub(super) enum NiketsuMessage {
    /// The host's room state, to every member.
    RoomState(RoomStateMsg),
    /// A line of the room's chat, from the host to every member but the
    /// author of a chat line.
    Line(LineMsg),
    /// A client asks the host for a change of the room. A field rather
    /// than a newtype: the tag of a message needs a map to go in.
    Intent { intent: Intent },
    /// A member asks the host to introduce it to another member, or says
    /// that its NAT is open for one, as a guest tells the relay. Boxed, as
    /// a description is larger than every other message.
    Punch { punch: Box<ToIntroducer> },
    /// The host introduces a member to another, as the relay a guest to its
    /// host.
    Punched { punched: Box<FromIntroducer> },
}

impl From<Intent> for NiketsuMessage {
    fn from(intent: Intent) -> Self {
        Self::Intent { intent }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use libp2p::PeerId;
    use niketsu_core::playlist::Playlist;
    use niketsu_core::room::HistorySteps;
    use niketsu_core::user::User;

    use super::*;

    /// The codec of a frame.
    fn cbor_roundtrip(msg: NiketsuMessage) -> NiketsuMessage {
        let bytes = cbor4ii::serde::to_vec(Vec::new(), &msg).unwrap();
        cbor4ii::serde::from_slice(&bytes).unwrap()
    }

    #[test]
    fn room_messages_survive_the_wire() {
        let bob = User {
            name: "bob".into(),
            ready: true,
            loaded: Some("ep1".into()),
            ..Default::default()
        };
        let messages = [
            NiketsuMessage::RoomState(RoomStateMsg {
                jumps: 1,
                playlist: Some(Playlist::from_iter(["ep1", "ep2"])),
                history: Some(PlaylistHistoryMsg {
                    number: 7,
                    steps: HistorySteps {
                        undo: true,
                        redo: false,
                    },
                }),
                video: Some("ep1".into()),
                position: Duration::from_millis(1500),
                paused: false,
                speed: 1.5,
                users: BTreeMap::from([(PeerId::random(), bob.clone())]),
            }),
            Intent::CachePause.into(),
            Intent::UndoPlaylist.into(),
            Intent::RedoPlaylist.into(),
            Intent::Ended("ep1".into()).into(),
            Intent::Seek {
                video: "ep1".into(),
                position: Duration::from_millis(1500),
            }
            .into(),
            NiketsuMessage::RoomState(RoomStateMsg::default()),
            Intent::Speed(1.5).into(),
            Intent::Playlist(Playlist::from_iter(["ep1"])).into(),
            Intent::Status(bob).into(),
            Intent::Chat("hello".into()).into(),
            NiketsuMessage::Line(LineMsg {
                actor: "alice".into(),
                message: "alice paused playback".into(),
                kind: LineKind::Action,
                playback: true,
            }),
            NiketsuMessage::Line(LineMsg {
                actor: "alice".into(),
                message: "hello".into(),
                kind: LineKind::Chat {
                    author: PeerId::random(),
                },
                playback: false,
            }),
            NiketsuMessage::Punch {
                punch: Box::new(ToIntroducer::Meet(PeerId::random())),
            },
            NiketsuMessage::Punched {
                punched: Box::new(FromIntroducer::Dial {
                    other: niketsu_protocol::punch::Other {
                        peer: PeerId::random(),
                        addr: "198.51.100.1:4000".parse().unwrap(),
                    },
                    local: vec!["192.168.1.2:4000".parse().unwrap()],
                }),
            },
        ];
        for msg in messages {
            assert_eq!(cbor_roundtrip(msg.clone()), msg);
        }
    }

    /// The room's messages as the version before the playlist's history
    /// (`main` at `990fd61`) has them, field for field as on the wire.
    mod released {
        use std::collections::BTreeMap;

        use libp2p::PeerId;
        use niketsu_core::communicator::LineKind;
        use niketsu_core::playlist::{Playlist, Video};
        use niketsu_core::user::User;
        use serde::{Deserialize, Serialize};

        #[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct RoomStateMsg {
            pub jumps: u64,
            pub playlist: Option<Playlist>,
            pub video: Option<Video>,
            /// In milliseconds, as `serde_millis` writes a duration.
            pub position: u64,
            pub paused: bool,
            pub speed: f64,
            pub users: BTreeMap<PeerId, User>,
        }

        #[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct LineMsg {
            pub actor: String,
            pub message: String,
            pub kind: LineKind,
        }

        #[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub enum Intent {
            Pause,
            CachePause,
            Start,
            Speed(f64),
            Seek { video: Video, position: u64 },
            Select { video: Option<Video>, position: u64 },
            Ended(Video),
            Playlist(Playlist),
            Status(User),
            Chat(String),
        }

        #[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
        #[serde(tag = "type")]
        #[serde(rename_all = "camelCase")]
        pub enum NiketsuMessage {
            RoomState(RoomStateMsg),
            Line(LineMsg),
            Intent { intent: Intent },
        }
    }

    fn cbor<T: Serialize, U: for<'de> Deserialize<'de>>(msg: &T) -> Result<U, String> {
        let bytes = cbor4ii::serde::to_vec(Vec::new(), msg).unwrap();
        cbor4ii::serde::from_slice(&bytes).map_err(|error| error.to_string())
    }

    /// A host of this version and a member of the version before it read
    /// each other's room states: the history is a field the old one reads
    /// past, and its absence the new one reads as no history.
    #[test]
    fn a_room_state_is_read_by_the_version_before_and_from_it() {
        let playlist = Some(Playlist::from_iter(["ep1", "ep2"]));
        let new = NiketsuMessage::RoomState(RoomStateMsg {
            jumps: 3,
            playlist: playlist.clone(),
            history: Some(PlaylistHistoryMsg::default()),
            position: Duration::from_millis(1500),
            speed: 1.0,
            ..Default::default()
        });
        let old = released::NiketsuMessage::RoomState(released::RoomStateMsg {
            jumps: 3,
            playlist: playlist.clone(),
            position: 1500,
            speed: 1.0,
            ..Default::default()
        });

        assert_eq!(cbor::<_, released::NiketsuMessage>(&new), Ok(old.clone()));
        let NiketsuMessage::RoomState(read) = cbor::<_, NiketsuMessage>(&old).unwrap() else {
            panic!("not a room state");
        };
        assert_eq!(read.history, None);
        assert_eq!(read.playlist, playlist);
        assert_eq!(read.position, Duration::from_millis(1500));
    }

    /// The same for a line: the old one reads past what it is about, and
    /// the new one takes it from the old as about nothing.
    #[test]
    fn a_line_is_read_by_the_version_before_and_from_it() {
        let new = NiketsuMessage::Line(LineMsg {
            actor: "alice".into(),
            message: "alice paused playback".into(),
            kind: LineKind::Action,
            playback: true,
        });
        let old = released::NiketsuMessage::Line(released::LineMsg {
            actor: "alice".into(),
            message: "alice paused playback".into(),
            kind: LineKind::Action,
        });

        assert_eq!(cbor::<_, released::NiketsuMessage>(&new), Ok(old.clone()));
        let NiketsuMessage::Line(read) = cbor::<_, NiketsuMessage>(&old).unwrap() else {
            panic!("not a line");
        };
        assert!(!read.playback);
    }

    /// Why a follower asks only a host that keeps a history for a step:
    /// the version before cannot read one, and its stream ends on a frame
    /// it cannot read.
    #[test]
    fn the_version_before_cannot_read_an_undo() {
        for intent in [Intent::UndoPlaylist, Intent::RedoPlaylist] {
            let read = cbor::<_, released::NiketsuMessage>(&NiketsuMessage::from(intent));
            assert!(read.is_err(), "{read:?}");
        }
        let change = NiketsuMessage::from(Intent::Playlist(Playlist::from_iter(["ep1"])));
        assert!(cbor::<_, released::NiketsuMessage>(&change).is_ok());
    }
}
