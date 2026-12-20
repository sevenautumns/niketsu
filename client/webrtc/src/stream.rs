//! What both sides' connections read from, and how one ends.

use std::collections::VecDeque;
use std::io;
use std::task::{Context, Poll, Waker};

#[derive(Clone, Debug)]
pub(crate) enum Ended {
    Closed,
    Failed(String),
}

impl From<Ended> for io::Error {
    fn from(ended: Ended) -> Self {
        match ended {
            Ended::Closed => io::ErrorKind::BrokenPipe.into(),
            Ended::Failed(why) => io::Error::other(why),
        }
    }
}

/// What arrived and was not read yet. It is not bounded here: a browser
/// cannot hold a sender back, so neither side does. The windows of yamux
/// above bound it: 256 KiB a stream to begin with, grown to fit the link,
/// and at most 1 GiB for all streams of a connection.
#[derive(Default)]
pub(crate) struct Received {
    messages: VecDeque<Vec<u8>>,
    /// How much of the first message was read.
    read: usize,
    ended: Option<Ended>,
    reader: Option<Waker>,
}

impl Received {
    /// Gives the reader to wake.
    #[must_use]
    pub(crate) fn push(&mut self, message: Vec<u8>) -> Option<Waker> {
        if message.is_empty() {
            return None;
        }
        self.messages.push_back(message);
        self.reader.take()
    }

    /// The first reason given holds. Gives the reader to wake.
    #[must_use]
    pub(crate) fn end(&mut self, why: Ended) -> Option<Waker> {
        self.ended.get_or_insert(why);
        self.reader.take()
    }

    pub(crate) fn ended(&self) -> Option<&Ended> {
        self.ended.as_ref()
    }

    /// What arrived first, then the end: closed is the end of the stream,
    /// anything else an error.
    pub(crate) fn poll_read(
        &mut self,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        if let Some(first) = self.messages.front() {
            let n = buf.len().min(first.len() - self.read);
            buf[..n].copy_from_slice(&first[self.read..self.read + n]);
            self.read += n;
            if self.read == first.len() {
                self.messages.pop_front();
                self.read = 0;
            }
            return Poll::Ready(Ok(n));
        }
        match self.ended.clone() {
            Some(Ended::Closed) => Poll::Ready(Ok(0)),
            Some(failed) => Poll::Ready(Err(failed.into())),
            None => {
                self.reader = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::task::Waker;

    use super::*;

    fn read(received: &mut Received, n: usize) -> Poll<io::Result<Vec<u8>>> {
        let mut buf = vec![0; n];
        let mut cx = Context::from_waker(Waker::noop());
        received
            .poll_read(&mut cx, &mut buf)
            .map_ok(|n| buf[..n].to_vec())
    }

    #[test]
    fn messages_are_read_in_order_across_their_bounds_then_the_end() {
        let mut received = Received::default();
        assert!(read(&mut received, 4).is_pending());
        assert!(received.push(b"abc".to_vec()).is_some(), "the reader waits");
        _ = received.push(Vec::new());
        _ = received.push(b"de".to_vec());
        _ = received.end(Ended::Closed);
        let mut got = Vec::new();
        while let Poll::Ready(Ok(part)) = read(&mut received, 2) {
            if part.is_empty() {
                break;
            }
            got.extend(part);
        }
        assert_eq!(got, b"abcde");
    }

    #[test]
    fn a_failure_is_an_error_once_all_that_arrived_is_read() {
        let mut received = Received::default();
        _ = received.push(b"a".to_vec());
        _ = received.end(Ended::Failed("gone".into()));
        _ = received.end(Ended::Closed);
        assert!(matches!(read(&mut received, 4), Poll::Ready(Ok(a)) if a == b"a"));
        assert!(matches!(read(&mut received, 4), Poll::Ready(Err(_))));
    }
}
