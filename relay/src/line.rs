//! The peers' lines: a stream each peer keeps to the relay, over which the
//! relay introduces a guest to the host of its room (see
//! [`niketsu_protocol::punch`]). Each line is carried by a task of its own,
//! which hands the relay what the peer said and writes what the relay tells
//! it.

use std::collections::HashMap;

use futures::{AsyncReadExt, StreamExt};
use libp2p::{PeerId, Stream};
use libp2p_stream::IncomingStreams;
use niketsu_protocol::frame;
use niketsu_protocol::punch::{FromIntroducer, MESSAGE_MAXIMUM, ToIntroducer};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::debug;

use crate::timing::LINE_WRITE_TIMEOUT;

/// Which of a peer's lines something came from: a peer that opens another
/// one ends the one before.
pub(crate) type LineId = u64;

/// What came on a line: a message, or `None` once it ended.
pub(crate) type Heard = (PeerId, LineId, Option<ToIntroducer>);

pub(crate) struct Lines {
    arriving: IncomingStreams,
    open: HashMap<PeerId, (LineId, UnboundedSender<FromIntroducer>)>,
    next: LineId,
    heard: UnboundedReceiver<Heard>,
    hear: UnboundedSender<Heard>,
}

impl Lines {
    pub(crate) fn new(arriving: IncomingStreams) -> Self {
        let (hear, heard) = unbounded_channel();
        Self {
            arriving,
            open: HashMap::new(),
            next: 0,
            heard,
            hear,
        }
    }

    /// What the next line said. A line that a peer opens meanwhile is the
    /// peer's from then on.
    pub(crate) async fn next(&mut self) -> Heard {
        loop {
            tokio::select! {
                Some((peer, stream)) = self.arriving.next() => self.open(peer, stream),
                Some(heard) = self.heard.recv() => return heard,
            }
        }
    }

    fn open(&mut self, peer: PeerId, stream: Stream) {
        let (tell, told) = unbounded_channel();
        let id = self.next;
        self.next += 1;
        debug!(%peer, "A peer opened its line");
        // an earlier line of the peer ends with its sender
        self.open.insert(peer, (id, tell));
        tokio::spawn(carry(peer, id, stream, told, self.hear.clone()));
    }

    /// Whether `id` is the line `peer` has now.
    pub(crate) fn is_current(&self, peer: &PeerId, id: LineId) -> bool {
        self.open.get(peer).is_some_and(|(open, _)| *open == id)
    }

    pub(crate) fn has(&self, peer: &PeerId) -> bool {
        self.open.contains_key(peer)
    }

    pub(crate) fn ended(&mut self, peer: &PeerId) {
        self.open.remove(peer);
    }

    /// Tells `peer` `msg` on its line, if it has one.
    pub(crate) fn tell(&self, peer: PeerId, msg: FromIntroducer) {
        match self.open.get(&peer) {
            Some((_, line)) => drop(line.send(msg)),
            None => debug!(%peer, ?msg, "No line to tell a peer on"),
        }
    }
}

/// Carries one line until it ends: the peer ended it, sent what is no
/// message or is larger than one, a write did not get through in time, or
/// the relay let go of it.
async fn carry(
    peer: PeerId,
    id: LineId,
    stream: Stream,
    mut told: UnboundedReceiver<FromIntroducer>,
    hear: UnboundedSender<Heard>,
) {
    let (mut read, mut write) = stream.split();
    let reading = async {
        loop {
            match frame::read(&mut read, MESSAGE_MAXIMUM).await {
                Ok(msg) => {
                    if hear.send((peer, id, Some(msg))).is_err() {
                        return;
                    }
                }
                Err(error) => return debug!(%peer, %error, "A line ended"),
            }
        }
    };
    let writing = async {
        while let Some(msg) = told.recv().await {
            let written = frame::write(&mut write, &msg, MESSAGE_MAXIMUM);
            match tokio::time::timeout(LINE_WRITE_TIMEOUT, written).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => return debug!(%peer, %error, "Failed to write to a line"),
                Err(_) => return debug!(%peer, "A write to a line took too long"),
            }
        }
    };
    tokio::select! {
        () = reading => {}
        () = writing => {}
    }
    hear.send((peer, id, None)).ok();
}
