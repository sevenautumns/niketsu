//! How a message reads as a line in the chat.

use arcstr::ArcStr;
use multiaddr::PeerId;

use super::messages::*;
use crate::ui::present::clock;
use crate::ui::{MessageLevel, MessageSource, PlayerMessage};

impl From<ConnectedMsg> for PlayerMessage {
    fn from(_: ConnectedMsg) -> Self {
        PlayerMessage::new(
            "Joined the room".to_string(),
            MessageSource::Internal,
            MessageLevel::Normal,
        )
    }
}

impl Intent {
    /// The line telling the room what the host did for this intent of
    /// `actor`, the user at `peer`. A user's status gets none, the user
    /// list shows it.
    pub(crate) fn line(&self, actor: &ArcStr, peer: PeerId) -> Option<LineMsg> {
        let message = match self {
            Intent::Pause | Intent::CachePause => format!("{actor} paused playback"),
            Intent::Start => format!("{actor} started playback"),
            Intent::Speed(speed) => format!("{actor} changed playback speed to {speed}"),
            Intent::Seek { position, .. } => format!("{actor} jumped to {}", clock(*position)),
            Intent::Select {
                video: Some(video), ..
            } => format!("{actor} switched to {}", video.as_str()),
            Intent::Select { video: None, .. } => format!("{actor} closed the video"),
            Intent::Playlist(_) => format!("{actor} changed playlist"),
            Intent::UndoPlaylist => format!("{actor} undid a playlist change"),
            Intent::RedoPlaylist => format!("{actor} redid a playlist change"),
            Intent::Chat(message) => {
                return Some(LineMsg {
                    actor: actor.clone(),
                    message: message.clone(),
                    kind: LineKind::Chat { author: peer },
                    playback: false,
                });
            }
            // the line of an ended video is that of the selection after it
            Intent::Status(_) | Intent::Ended(_) => return None,
        };
        Some(LineMsg {
            actor: actor.clone(),
            message,
            kind: LineKind::Action,
            playback: self.is_playback(),
        })
    }

    /// Whether it changes what the room plays, or how.
    fn is_playback(&self) -> bool {
        match self {
            Intent::Pause
            | Intent::CachePause
            | Intent::Start
            | Intent::Speed(_)
            | Intent::Seek { .. }
            | Intent::Select { .. }
            | Intent::Ended(_) => true,
            Intent::Playlist(_)
            | Intent::UndoPlaylist
            | Intent::RedoPlaylist
            | Intent::Status(_)
            | Intent::Chat(_) => false,
        }
    }
}

impl From<LineMsg> for PlayerMessage {
    fn from(value: LineMsg) -> Self {
        let source = match value.kind {
            LineKind::Action if value.playback => MessageSource::Playback(value.actor),
            LineKind::Action => MessageSource::UserAction(value.actor),
            LineKind::Chat { .. } => MessageSource::UserMessage(value.actor),
        };
        PlayerMessage::new(value.message, source, MessageLevel::Normal)
    }
}

impl From<DisconnectedMsg> for PlayerMessage {
    fn from(value: DisconnectedMsg) -> Self {
        PlayerMessage::new(value.reason, MessageSource::Room, MessageLevel::Normal)
    }
}

impl PlayerMessage {
    /// The line telling this core's user that the room knows them by
    /// `name`, which another user went by when they asked for theirs.
    pub(crate) fn renamed(name: &ArcStr) -> Self {
        PlayerMessage::new(
            format!("Username changed to {name}"),
            MessageSource::Room,
            MessageLevel::Warn,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_whether_it_is_about_the_playback() {
        let bob = ArcStr::from("bob");
        let peer = PeerId::from_bytes(&[0x00, 4, 1, 1, 1, 1]).unwrap();
        let source = |intent: Intent| {
            let line = intent.line(&bob, peer).expect("a line");
            PlayerMessage::from(line).source.clone()
        };
        let playback = MessageSource::Playback(bob.clone());
        assert_eq!(source(Intent::Pause), playback);
        assert_eq!(source(Intent::Speed(1.5)), playback);
        let action = MessageSource::UserAction(bob.clone());
        assert_eq!(source(Intent::UndoPlaylist), action);
        let chat = MessageSource::UserMessage(bob.clone());
        assert_eq!(source(Intent::Chat("hello".into())), chat);
    }
}
