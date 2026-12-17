//! The attempts `Control` started, as libp2p sees them: one waits to be
//! dialed, the other comes in.

use std::collections::{HashMap, VecDeque};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use libp2p::Multiaddr;
use libp2p::core::transport::{DialOpts, ListenerId, TransportError, TransportEvent};

use crate::{Connection, Error, sdp};

/// What a platform's attempt ends in: the connection once its channel is
/// open, or why it never was.
pub(crate) type Opening = oneshot::Receiver<Result<Connection, Error>>;

#[derive(Default)]
pub(crate) struct Shared(Mutex<Attempts>);

#[derive(Default)]
struct Attempts {
    /// Offers that were answered, by the address that dials them.
    to_dial: HashMap<Multiaddr, Opening>,
    incoming: VecDeque<Incoming>,
    waker: Option<Waker>,
    /// The transport is gone, and with it whoever would take an attempt.
    closed: bool,
}

struct Incoming {
    opening: Opening,
    local: Multiaddr,
    remote: Multiaddr,
}

impl Shared {
    fn attempts(&self) -> MutexGuard<'_, Attempts> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn expect(&self, addr: Multiaddr, opening: Opening) -> Result<(), Error> {
        let mut attempts = self.attempts();
        if attempts.closed || attempts.to_dial.contains_key(&addr) {
            return Err(Error::Ended);
        }
        attempts.to_dial.insert(addr, opening);
        Ok(())
    }

    pub(crate) fn incoming(
        &self,
        opening: Opening,
        local: Multiaddr,
        remote: Multiaddr,
    ) -> Result<(), Error> {
        let mut attempts = self.attempts();
        if attempts.closed {
            return Err(Error::Ended);
        }
        attempts.incoming.push_back(Incoming {
            opening,
            local,
            remote,
        });
        if let Some(waker) = attempts.waker.take() {
            waker.wake();
        }
        Ok(())
    }
}

/// Dials what an answered offer gives, and brings in the connections of
/// answers. It listens nowhere: what comes in, comes through `Control`.
pub struct Transport {
    shared: Arc<Shared>,
    listener: ListenerId,
}

impl Transport {
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            listener: ListenerId::next(),
        }
    }
}

impl Drop for Transport {
    /// Ends every attempt nobody took.
    fn drop(&mut self) {
        let mut attempts = self.shared.attempts();
        attempts.closed = true;
        attempts.to_dial.clear();
        attempts.incoming.clear();
    }
}

fn opened(opening: Opening) -> BoxFuture<'static, Result<Connection, Error>> {
    opening.map(|r| r.unwrap_or(Err(Error::Ended))).boxed()
}

impl libp2p::core::Transport for Transport {
    type Output = Connection;
    type Error = Error;
    type ListenerUpgrade = BoxFuture<'static, Result<Connection, Error>>;
    type Dial = BoxFuture<'static, Result<Connection, Error>>;

    fn listen_on(&mut self, _: ListenerId, addr: Multiaddr) -> Result<(), TransportError<Error>> {
        Err(TransportError::MultiaddrNotSupported(addr))
    }

    fn remove_listener(&mut self, _: ListenerId) -> bool {
        false
    }

    fn dial(&mut self, addr: Multiaddr, _: DialOpts) -> Result<Self::Dial, TransportError<Error>> {
        let Some(key) = sdp::address(&addr) else {
            return Err(TransportError::MultiaddrNotSupported(addr));
        };
        match self.shared.attempts().to_dial.remove(&key) {
            Some(opening) => Ok(opened(opening)),
            None => Err(TransportError::Other(Error::NotExpected)),
        }
    }

    fn poll(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<TransportEvent<Self::ListenerUpgrade, Error>> {
        let mut attempts = self.shared.attempts();
        match attempts.incoming.pop_front() {
            Some(Incoming {
                opening,
                local,
                remote,
            }) => Poll::Ready(TransportEvent::Incoming {
                listener_id: self.listener,
                upgrade: opened(opening),
                local_addr: local,
                send_back_addr: remote,
            }),
            None => {
                attempts.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
