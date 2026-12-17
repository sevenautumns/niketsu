//! On a desktop or a phone: str0m, which does no I/O of its own, over a UDP
//! socket on every address of every interface, driven by a task of its own.

use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use futures::channel::oneshot;
use futures::{AsyncRead, AsyncWrite};
use n0_future::time::timeout;
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::net::{Protocol, Receive, Transmit};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcError};
use tokio::io::ReadBuf;
use tokio::net::UdpSocket;
use tokio::sync::Notify;
use tracing::debug;

mod stun;

use crate::transport::Opening;
use crate::{Config, Error, LABEL, MAX_UNSENT, MESSAGE, OPEN_TIMEOUT, StunServer};

/// With the system's usual 208 KiB the kernel drops datagrams once about
/// 112 KiB are under way, and SCTP waits a second for each one lost.
const RECEIVE_BUFFER: usize = 4 * 1024 * 1024;

/// How long a connection that is closed locally may take to tell the other
/// end.
const LINGER: Duration = Duration::from_secs(1);

/// How long the STUN server has to answer. Each offer and each answer waits
/// for it, and goes on without.
const STUN_WAIT: Duration = Duration::from_millis(500);

/// Larger than any datagram of WebRTC.
const DATAGRAM: usize = 2048;

impl From<RtcError> for Error {
    fn from(e: RtcError) -> Self {
        Error::WebRtc(e.to_string())
    }
}

pub(crate) struct Offering {
    rtc: Rtc,
    sockets: Sockets,
    pending: SdpPendingOffer,
}

pub(crate) async fn offer(config: &Config) -> Result<(String, Offering), Error> {
    let (mut rtc, sockets) = start(config).await?;
    let mut changes = rtc.sdp_api();
    changes.add_channel_with_config(ChannelConfig {
        label: LABEL.into(),
        ordered: true,
        reliability: Reliability::Reliable,
        negotiated: None,
        protocol: String::new(),
    });
    let Some((offer, pending)) = changes.apply() else {
        return Err(Error::WebRtc("an offer without a channel".into()));
    };
    let offering = Offering {
        rtc,
        sockets,
        pending,
    };
    Ok((offer.to_sdp_string(), offering))
}

impl Offering {
    pub(crate) async fn accept(mut self, answer: &str) -> Result<Opening, Error> {
        let answer = SdpAnswer::from_sdp_string(answer).map_err(description)?;
        self.rtc.sdp_api().accept_answer(self.pending, answer)?;
        Ok(spawn(self.rtc, self.sockets))
    }
}

pub(crate) async fn answer(config: &Config, offer: &str) -> Result<(String, Opening), Error> {
    let offer = SdpOffer::from_sdp_string(offer).map_err(description)?;
    let (mut rtc, sockets) = start(config).await?;
    let answer = rtc.sdp_api().accept_offer(offer)?;
    Ok((answer.to_sdp_string(), spawn(rtc, sockets)))
}

fn description(e: impl ToString) -> Error {
    Error::Description(e.to_string())
}

async fn start(config: &Config) -> Result<(Rtc, Sockets), Error> {
    let sockets = Sockets::bind().await?;
    // set here, not for the process: the app's crypto is not ours to choose
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let mut rtc = Rtc::builder()
        .set_crypto_provider(crypto)
        .build(Instant::now());
    for (_, addr) in &sockets.0 {
        if let Ok(candidate) = Candidate::host(*addr, "udp") {
            rtc.add_local_candidate(candidate);
        }
    }
    if let Some(server) = &config.stun {
        for (base, seen) in sockets.reflexive(server).await {
            if let Ok(candidate) = Candidate::server_reflexive(seen, base, "udp") {
                rtc.add_local_candidate(candidate);
            }
        }
    }
    Ok((rtc, sockets))
}

/// A socket on each address of the machine, so that a peer in the same
/// local network finds this one also while a VPN takes the way out.
struct Sockets(Vec<(UdpSocket, SocketAddr)>);

impl Sockets {
    async fn bind() -> Result<Self, Error> {
        let mut ips: Vec<IpAddr> = if_addrs::get_if_addrs()?
            .iter()
            // an IPv6 address on the link alone needs its interface named
            .filter(|i| !(i.ip().is_ipv6() && i.is_link_local()))
            .map(|i| i.ip())
            .collect();
        ips.sort();
        ips.dedup();
        let mut sockets = Vec::new();
        for ip in ips {
            match UdpSocket::bind((ip, 0)).await {
                Ok(socket) => {
                    if let Err(e) =
                        socket2::SockRef::from(&socket).set_recv_buffer_size(RECEIVE_BUFFER)
                    {
                        debug!(%ip, %e, "no larger receive buffer");
                    }
                    let addr = socket.local_addr()?;
                    sockets.push((socket, addr));
                }
                Err(e) => debug!(%ip, %e, "not bound"),
            }
        }
        match sockets.is_empty() {
            true => Err(Error::NoAddress),
            false => Ok(Self(sockets)),
        }
    }

    /// Where a STUN server sees each socket that it answers for, by the
    /// socket's address. The socket is the one the connection uses, so that
    /// a NAT keeps the same way open for it.
    async fn reflexive(&self, server: &StunServer) -> Vec<(SocketAddr, SocketAddr)> {
        let deadline = Instant::now() + STUN_WAIT;
        let left = || deadline.saturating_duration_since(Instant::now());
        let lookup = tokio::net::lookup_host((server.name.as_str(), server.port));
        let servers: Vec<SocketAddr> = match timeout(left(), lookup).await {
            Ok(Ok(addrs)) => addrs.collect(),
            Ok(Err(e)) => {
                debug!(name = server.name, %e, "no STUN server");
                return Vec::new();
            }
            Err(_) => return Vec::new(),
        };
        let mut asked = Vec::new();
        for (socket, addr) in &self.0 {
            let Some(&server) = servers.iter().find(|s| s.is_ipv4() == addr.is_ipv4()) else {
                continue;
            };
            let mut id = stun::Id::default();
            if getrandom::fill(&mut id).is_err() {
                return Vec::new();
            }
            if socket.send_to(&stun::request(&id), server).await.is_ok() {
                asked.push((*addr, server, id));
            }
        }
        let mut seen = Vec::new();
        let mut buf = vec![0; DATAGRAM];
        while !asked.is_empty() {
            let Ok((n, from, to)) = timeout(left(), self.recv(&mut buf)).await else {
                break;
            };
            let Some(i) = asked.iter().position(|&(a, s, _)| a == to && s == from) else {
                continue;
            };
            if let Some(addr) = stun::mapped(&buf[..n], &asked[i].2) {
                asked.swap_remove(i);
                if addr != to {
                    seen.push((to, addr));
                }
            }
        }
        seen
    }

    async fn send(&self, transmit: &Transmit) {
        let Some((socket, _)) = self.0.iter().find(|(_, a)| *a == transmit.source) else {
            return;
        };
        // an address of a candidate may be unreachable from here: ICE tries
        // others
        if let Err(e) = socket
            .send_to(&transmit.contents, transmit.destination)
            .await
        {
            debug!(to = %transmit.destination, %e, "not sent");
        }
    }

    /// The next datagram on any socket: its length, where it came from and
    /// where it arrived.
    async fn recv(&self, buf: &mut [u8]) -> (usize, SocketAddr, SocketAddr) {
        std::future::poll_fn(|cx| {
            for (socket, addr) in &self.0 {
                let mut read = ReadBuf::new(buf);
                match socket.poll_recv_from(cx, &mut read) {
                    Poll::Ready(Ok(from)) => {
                        return Poll::Ready((read.filled().len(), from, *addr));
                    }
                    // what the system says of a datagram sent before, or
                    // of the network, ends nothing; it is asked again soon
                    Poll::Ready(Err(e)) => {
                        debug!(%e, "not received");
                        cx.waker().wake_by_ref();
                    }
                    Poll::Pending => {}
                }
            }
            Poll::Pending
        })
        .await
    }
}

fn spawn(rtc: Rtc, sockets: Sockets) -> Opening {
    let (tx, rx) = oneshot::channel();
    n0_future::task::spawn(run(rtc, sockets, tx));
    rx
}

async fn run(rtc: Rtc, sockets: Sockets, tx: oneshot::Sender<Result<Connection, Error>>) {
    let mut waiting = Some(tx);
    let result = drive(rtc, sockets, &mut waiting).await;
    // the sockets are closed by now
    match (result, waiting) {
        (Err(e), Some(tx)) => _ = tx.send(Err(e)),
        (Err(e), None) => debug!(%e, "connection failed"),
        (Ok(()), _) => {}
    }
}

/// Runs the connection until str0m is done, or a local close has had its
/// time. `waiting` takes the connection once it is open.
async fn drive(
    rtc: Rtc,
    sockets: Sockets,
    waiting: &mut Option<oneshot::Sender<Result<Connection, Error>>>,
) -> Result<(), Error> {
    let shared = Arc::new(Shared {
        link: Mutex::new(Link::new(rtc)),
        notify: Notify::new(),
    });
    let result = drive_link(&shared, sockets, waiting).await;
    // whatever ends it, the connection hears of it
    let ended = match &result {
        Ok(()) => Ended::Closed,
        Err(e) => Ended::Failed(e.to_string()),
    };
    shared.link().end(ended);
    result
}

async fn drive_link(
    shared: &Arc<Shared>,
    sockets: Sockets,
    waiting: &mut Option<oneshot::Sender<Result<Connection, Error>>>,
) -> Result<(), Error> {
    let deadline = Instant::now() + OPEN_TIMEOUT;
    let mut buf = vec![0; DATAGRAM];
    loop {
        let Drained {
            transmits,
            timeout,
            open,
            alive,
            closing,
        } = shared.link().drain()?;
        for transmit in &transmits {
            sockets.send(transmit).await;
        }
        if !alive || closing.is_some_and(|since| since.elapsed() >= LINGER) {
            return Ok(());
        }
        let mut until = timeout;
        if open && let Some(tx) = waiting.take() {
            let connection = Connection {
                shared: shared.clone(),
            };
            // nobody took it: dropped, it closes
            _ = tx.send(Ok(connection));
        }
        if waiting.is_some() {
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            until = until.min(deadline);
        }
        if let Some(since) = closing {
            until = until.min(since + LINGER);
        }
        tokio::select! {
            (n, from, to) = sockets.recv(&mut buf) => shared.link().receive(from, to, &buf[..n])?,
            () = n0_future::time::sleep_until(until.into()) => {
                shared.link().input(Input::Timeout(Instant::now()))?
            }
            () = shared.notify.notified() => {}
            () = given_up(waiting) => return Ok(()),
        }
    }
}

/// Resolves when whoever waited for the connection is gone, before it was
/// open.
async fn given_up<T>(waiting: &mut Option<oneshot::Sender<T>>) {
    match waiting {
        Some(tx) => tx.cancellation().await,
        None => std::future::pending().await,
    }
}

/// What the driver and the connection share.
struct Shared {
    link: Mutex<Link>,
    /// Wakes the driver: there is something to send, or to close.
    notify: Notify,
}

impl Shared {
    fn link(&self) -> MutexGuard<'_, Link> {
        self.link
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct Link {
    rtc: Rtc,
    channel: Option<ChannelId>,
    /// What arrived and was not read yet, and how much of the first was.
    /// Not bounded here: a browser cannot hold a sender back, so neither
    /// does this side. Yamux's windows bound it.
    inbound: VecDeque<Vec<u8>>,
    read: usize,
    ended: Option<Ended>,
    /// When this side closed it.
    closing: Option<Instant>,
    reader: Option<Waker>,
    writer: Option<Waker>,
}

#[derive(Clone)]
enum Ended {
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

struct Drained {
    transmits: Vec<Transmit>,
    timeout: Instant,
    open: bool,
    alive: bool,
    closing: Option<Instant>,
}

impl Link {
    fn new(rtc: Rtc) -> Self {
        Self {
            rtc,
            channel: None,
            inbound: VecDeque::new(),
            read: 0,
            ended: None,
            closing: None,
            reader: None,
            writer: None,
        }
    }

    /// Takes all str0m has to say.
    fn drain(&mut self) -> Result<Drained, Error> {
        let mut transmits = Vec::new();
        let timeout = loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(t)) => break t,
                Ok(Output::Transmit(t)) => transmits.push(t),
                Ok(Output::Event(e)) => self.event(e),
                Err(e) => {
                    self.end(Ended::Failed(e.to_string()));
                    return Err(e.into());
                }
            }
        };
        if self.writer.is_some() && (self.ended.is_some() || self.room(MESSAGE)) {
            wake(&mut self.writer);
        }
        Ok(Drained {
            transmits,
            timeout,
            open: self.channel.is_some(),
            alive: self.rtc.is_alive(),
            closing: self.closing,
        })
    }

    fn event(&mut self, event: Event) {
        match event {
            // the offerer opens one; any other is not ours
            Event::ChannelOpen(id, _) if self.channel.is_none() => self.channel = Some(id),
            Event::ChannelData(data) if Some(data.id) == self.channel && !data.data.is_empty() => {
                self.inbound.push_back(data.data);
                wake(&mut self.reader);
            }
            Event::ChannelClose(id) if Some(id) == self.channel => self.end(Ended::Closed),
            Event::Closed => self.end(Ended::Closed),
            // "disconnected" may come back, and does: what is gone, pings
            // above find out
            Event::IceConnectionStateChange(state) => debug!(?state, "ICE"),
            _ => {}
        }
    }

    fn receive(&mut self, from: SocketAddr, to: SocketAddr, datagram: &[u8]) -> Result<(), Error> {
        let Ok(receive) = Receive::new(Protocol::Udp, from, to, datagram) else {
            return Ok(());
        };
        let input = Input::Receive(Instant::now(), receive);
        match self.rtc.accepts(&input) {
            true => self.input(input),
            false => Ok(()),
        }
    }

    fn input(&mut self, input: Input) -> Result<(), Error> {
        self.rtc.handle_input(input).map_err(|e| {
            self.end(Ended::Failed(e.to_string()));
            e.into()
        })
    }

    fn end(&mut self, why: Ended) {
        self.ended.get_or_insert(why);
        wake(&mut self.reader);
        wake(&mut self.writer);
    }

    fn close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now());
            if let Err(e) = self.rtc.close() {
                debug!(%e, "not closed cleanly");
            }
            self.end(Ended::Closed);
        }
    }

    /// Whether `n` more bytes may be written.
    fn room(&mut self, n: usize) -> bool {
        let channel = self.channel.and_then(|id| self.rtc.channel(id));
        channel.is_some_and(|mut c| c.buffered_amount() + n <= MAX_UNSENT)
    }
}

fn wake(waker: &mut Option<Waker>) {
    if let Some(waker) = waker.take() {
        waker.wake();
    }
}

/// The data channel as a byte stream.
pub struct Connection {
    shared: Arc<Shared>,
}

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let mut link = self.shared.link();
        let link = &mut *link;
        if let Some(front) = link.inbound.front() {
            let n = buf.len().min(front.len() - link.read);
            buf[..n].copy_from_slice(&front[link.read..link.read + n]);
            link.read += n;
            if link.read == front.len() {
                link.inbound.pop_front();
                link.read = 0;
            }
            return Poll::Ready(Ok(n));
        }
        match link.ended.clone() {
            Some(Ended::Closed) => Poll::Ready(Ok(0)),
            Some(failed) => Poll::Ready(Err(failed.into())),
            None => {
                link.reader = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut link = self.shared.link();
        if let Some(ended) = link.ended.clone() {
            return Poll::Ready(Err(ended.into()));
        }
        let n = buf.len().min(MESSAGE);
        if n == 0 {
            return Poll::Ready(Ok(0));
        }
        let written = match link.room(n) {
            true => link.channel.and_then(|id| link.rtc.channel(id)),
            false => None,
        }
        .map(|mut channel| channel.write(true, &buf[..n]));
        match written {
            Some(Ok(true)) => {
                drop(link);
                self.shared.notify.notify_one();
                Poll::Ready(Ok(n))
            }
            Some(Err(e)) => Poll::Ready(Err(io::Error::other(e))),
            Some(Ok(false)) | None => {
                link.writer = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    /// What is written is str0m's to deliver.
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.shared.link().close();
        self.shared.notify.notify_one();
        Poll::Ready(Ok(()))
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shared.link().close();
        self.shared.notify.notify_one();
    }
}
