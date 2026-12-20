//! This peer's line: the stream it keeps to the relay, over which the relay
//! introduces it to the host of its room (see [`niketsu_protocol::punch`]).
//! A peer opens it before it asks for a room, so that the relay has it by
//! the time a guest asks to meet this peer as its host. A guest lets go of
//! it once it is linked to its host; a host keeps it as long as its room.

use futures::AsyncReadExt;
use libp2p::{PeerId, Stream, StreamProtocol};
use libp2p_stream::{Control, OpenStreamError};
use n0_future::time::timeout;
use niketsu_protocol::frame;
use niketsu_protocol::punch::{FromIntroducer, LINE_PROTOCOL, MESSAGE_MAXIMUM, ToIntroducer};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::debug;

use crate::timing::MESSAGE_REQUEST_TIMEOUT;

/// Opens the line to `relay`.
pub(super) async fn open(mut control: Control, relay: PeerId) -> Result<Stream, OpenStreamError> {
    control
        .open_stream(relay, StreamProtocol::new(LINE_PROTOCOL))
        .await
}

/// The session's ends of the line, which a task carries.
pub(crate) struct Line(
    Option<(
        UnboundedSender<ToIntroducer>,
        UnboundedReceiver<FromIntroducer>,
    )>,
);

impl Line {
    pub(super) fn carry(stream: Stream) -> Self {
        let (say, said) = unbounded_channel();
        let (hear, heard) = unbounded_channel();
        n0_future::task::spawn(carry(stream, said, hear));
        Self(Some((say, heard)))
    }

    /// No line: it says nothing and never ends.
    pub(crate) fn none() -> Self {
        Self(None)
    }

    pub(super) fn say(&self, msg: ToIntroducer) {
        match &self.0 {
            Some((say, _)) => drop(say.send(msg)),
            None => debug!(?msg, "No line to say this on"),
        }
    }

    /// What the relay says next, or `None` once when the line ended. Never
    /// without a line.
    pub(super) async fn next(&mut self) -> Option<FromIntroducer> {
        let heard = match &mut self.0 {
            Some((_, heard)) => heard.recv().await,
            None => return std::future::pending().await,
        };
        if heard.is_none() {
            self.0 = None;
        }
        heard
    }
}

/// Carries the line until it ends: the relay ended it, sent what is no
/// message, a write did not get through in time, or the session let go of
/// it.
async fn carry(
    stream: Stream,
    mut said: UnboundedReceiver<ToIntroducer>,
    hear: UnboundedSender<FromIntroducer>,
) {
    let (mut read, mut write) = stream.split();
    let reading = async {
        loop {
            match frame::read(&mut read, MESSAGE_MAXIMUM).await {
                Ok(msg) => {
                    if hear.send(msg).is_err() {
                        return;
                    }
                }
                Err(error) => return debug!(%error, "The line ended"),
            }
        }
    };
    let writing = async {
        while let Some(msg) = said.recv().await {
            let written = frame::write(&mut write, &msg, MESSAGE_MAXIMUM);
            match timeout(MESSAGE_REQUEST_TIMEOUT, written).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => return debug!(%error, "Failed to write to the line"),
                Err(_) => return debug!("A write to the line took too long"),
            }
        }
    };
    tokio::select! {
        () = reading => {}
        () = writing => {}
    }
}
