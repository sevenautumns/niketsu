//! In a browser: its own RTCPeerConnection, which gathers the addresses and
//! asks the STUN server itself. Its objects are not `Send`, which libp2p's
//! transports have to be; a page has one thread, so `SendWrapper` holds
//! them.
//!
//! The browser calls a handler of a channel also for an event it queued
//! before the handler's closure was dropped, and a closure dropped is a
//! panic then: every handler is taken off before its closure goes. A
//! handler wakes no task itself either, as polling could start within the
//! browser's call, while it holds the closure.

use std::cell::RefCell;
use std::future::poll_fn;
use std::io;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use futures::channel::oneshot;
use futures::future::{Either, select};
use futures::{AsyncRead, AsyncWrite};
use js_sys::{Array, ArrayBuffer, Uint8Array};
use send_wrapper::SendWrapper;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    MessageEvent, RtcConfiguration, RtcDataChannel, RtcDataChannelEvent, RtcDataChannelInit,
    RtcDataChannelState, RtcDataChannelType, RtcIceConnectionState, RtcIceGatheringState,
    RtcIceServer, RtcPeerConnection, RtcSdpType, RtcSessionDescriptionInit,
};

use crate::stream::{Ended, Received};
use crate::transport::Opening;
use crate::unsent::Unsent;
use crate::{Config, Error, LABEL, MESSAGE, StunServer};

/// How long the browser has to gather its addresses, which includes asking
/// the STUN server. What it has by then is in the description.
const GATHER_WAIT: Duration = Duration::from_secs(1);

pub(crate) struct Offering(SendWrapper<Link>, Duration);

pub(crate) async fn offer(config: &Config) -> Result<(String, Offering), Error> {
    let (stun, open_timeout) = (config.stun.clone(), config.open_timeout);
    SendWrapper::new(async move {
        let link = Link::new(stun.as_ref())?;
        let init = RtcDataChannelInit::new();
        init.set_ordered(true);
        let channel = link
            .pc
            .create_data_channel_with_data_channel_dict(LABEL, &init);
        link.adopt(channel);
        let offer = JsFuture::from(link.pc.create_offer()).await.map_err(js)?;
        let offer = link.describe(offer.unchecked_into()).await?;
        Ok((offer, Offering(SendWrapper::new(link), open_timeout)))
    })
    .await
}

impl Offering {
    pub(crate) async fn accept(self, answer: &str) -> Result<Opening, Error> {
        let (Offering(link, open_timeout), answer) = (self, answer.to_owned());
        SendWrapper::new(async move {
            let link = link.take();
            link.take(RtcSdpType::Answer, &answer).await?;
            Ok(spawn(link, open_timeout))
        })
        .await
    }
}

pub(crate) async fn answer(config: &Config, offer: &str) -> Result<(String, Opening), Error> {
    let (stun, offer) = (config.stun.clone(), offer.to_owned());
    let open_timeout = config.open_timeout;
    SendWrapper::new(async move {
        let link = Link::new(stun.as_ref())?;
        link.take(RtcSdpType::Offer, &offer).await?;
        let answer = JsFuture::from(link.pc.create_answer()).await.map_err(js)?;
        let answer = link.describe(answer.unchecked_into()).await?;
        Ok((answer, spawn(link, open_timeout)))
    })
    .await
}

fn js(e: JsValue) -> Error {
    let why = match e.dyn_ref::<js_sys::Error>() {
        Some(e) => e.message().into(),
        None => format!("{e:?}"),
    };
    Error::WebRtc(why)
}

/// Wakes `waker` once the browser's call has returned.
fn wake_later(waker: Option<Waker>) {
    if let Some(waker) = waker {
        spawn_local(async move { waker.wake() });
    }
}

/// Waits, in a task of its own, for the channel to open, `open_timeout` at
/// most.
fn spawn(link: Link, open_timeout: Duration) -> Opening {
    let (mut tx, rx) = oneshot::channel();
    spawn_local(async move {
        let opened = {
            let open = pin!(link.opened());
            let timeout = pin!(n0_future::time::sleep(open_timeout));
            match select(open, select(timeout, tx.cancellation())).await {
                Either::Left((opened, _)) => opened,
                Either::Right((Either::Left(_), _)) => Err(Error::Timeout(open_timeout)),
                // whoever waited is gone
                Either::Right((Either::Right(_), _)) => return,
            }
        };
        let connection = opened.map(|()| Connection(SendWrapper::new(link)));
        _ = tx.send(connection);
    });
    rx
}

#[derive(Default)]
struct State {
    channel: Option<RtcDataChannel>,
    open: bool,
    received: Received,
    unsent: Unsent,
    opener: Option<Waker>,
    writer: Option<Waker>,
}

impl State {
    fn end(&mut self, why: Ended) {
        wake_later(self.received.end(why));
        wake_later(self.opener.take());
        wake_later(self.writer.take());
    }
}

type Handler = Closure<dyn FnMut()>;

/// What a channel's events do.
struct Handlers {
    open: Handler,
    message: Closure<dyn FnMut(MessageEvent)>,
    close: Handler,
    low: Handler,
}

impl Handlers {
    fn new(state: &Rc<RefCell<State>>) -> Self {
        let on = |f: fn(&mut State)| {
            let state = state.clone();
            Closure::new(move || f(&mut state.borrow_mut()))
        };
        let message = {
            let state = state.clone();
            Closure::new(move |e: MessageEvent| {
                // a text is none of ours
                if let Ok(data) = e.data().dyn_into::<ArrayBuffer>() {
                    let message = Uint8Array::new(&data).to_vec();
                    wake_later(state.borrow_mut().received.push(message));
                }
            })
        };
        Self {
            open: on(|s| {
                s.open = true;
                wake_later(s.opener.take());
            }),
            message,
            close: on(|s| s.end(Ended::Closed)),
            low: on(|s| wake_later(s.writer.take())),
        }
    }

    fn attach(&self, channel: &RtcDataChannel) {
        channel.set_onopen(Some(self.open.as_ref().unchecked_ref()));
        channel.set_onmessage(Some(self.message.as_ref().unchecked_ref()));
        channel.set_onclose(Some(self.close.as_ref().unchecked_ref()));
        channel.set_onbufferedamountlow(Some(self.low.as_ref().unchecked_ref()));
    }

    fn detach(channel: &RtcDataChannel) {
        channel.set_onopen(None);
        channel.set_onmessage(None);
        channel.set_onclose(None);
        channel.set_onbufferedamountlow(None);
    }
}

/// A peer connection and its one channel.
struct Link {
    pc: RtcPeerConnection,
    state: Rc<RefCell<State>>,
    handlers: Rc<Handlers>,
    // held for as long as the browser may call them
    _ice: Handler,
    /// The answerer's channel comes from the offerer.
    _announced: Closure<dyn FnMut(RtcDataChannelEvent)>,
}

impl Link {
    fn new(stun: Option<&StunServer>) -> Result<Self, Error> {
        let config = RtcConfiguration::new();
        if let Some(StunServer { name, port }) = stun {
            let server = RtcIceServer::new();
            let host = match name.contains(':') {
                true => format!("[{name}]"),
                false => name.clone(),
            };
            server.set_urls(&format!("stun:{host}:{port}").into());
            config.set_ice_servers(&Array::of1(&server));
        }
        let pc = RtcPeerConnection::new_with_configuration(&config).map_err(js)?;
        let state = Rc::new(RefCell::new(State::default()));
        let handlers = Rc::new(Handlers::new(&state));
        let ice = {
            let (pc, state) = (pc.clone(), state.clone());
            // "disconnected" may come back, and does: what is gone, pings
            // above find out
            Closure::new(move || match pc.ice_connection_state() {
                RtcIceConnectionState::Failed => {
                    state.borrow_mut().end(Ended::Failed("ICE failed".into()))
                }
                RtcIceConnectionState::Closed => state.borrow_mut().end(Ended::Closed),
                _ => {}
            })
        };
        pc.set_oniceconnectionstatechange(Some(ice.as_ref().unchecked_ref()));
        let announced = {
            let (state, handlers) = (state.clone(), handlers.clone());
            Closure::new(move |e: RtcDataChannelEvent| {
                let channel = e.channel();
                let taken = state.borrow().channel.is_some();
                match taken {
                    // one is ours, any other is not
                    true => channel.close(),
                    false => adopt(&state, &handlers, channel),
                }
            })
        };
        pc.set_ondatachannel(Some(announced.as_ref().unchecked_ref()));
        Ok(Self {
            pc,
            state,
            handlers,
            _ice: ice,
            _announced: announced,
        })
    }

    fn adopt(&self, channel: RtcDataChannel) {
        adopt(&self.state, &self.handlers, channel);
    }

    async fn take(&self, kind: RtcSdpType, sdp: &str) -> Result<(), Error> {
        let description = RtcSessionDescriptionInit::new(kind);
        description.set_sdp(sdp);
        let set = self.pc.set_remote_description(&description);
        JsFuture::from(set).await.map_err(js)?;
        Ok(())
    }

    /// Sets this side's description, and gives it once the addresses are
    /// in it.
    async fn describe(&self, description: RtcSessionDescriptionInit) -> Result<String, Error> {
        let set = self.pc.set_local_description(&description);
        JsFuture::from(set).await.map_err(js)?;
        let gathered = Rc::new(RefCell::new((false, None::<Waker>)));
        let on: Handler = {
            let (pc, gathered) = (self.pc.clone(), gathered.clone());
            Closure::new(move || {
                if pc.ice_gathering_state() == RtcIceGatheringState::Complete {
                    let mut gathered = gathered.borrow_mut();
                    gathered.0 = true;
                    wake_later(gathered.1.take());
                }
            })
        };
        self.pc
            .set_onicegatheringstatechange(Some(on.as_ref().unchecked_ref()));
        let complete = poll_fn(|cx| {
            let mut gathered = gathered.borrow_mut();
            if gathered.0 || self.pc.ice_gathering_state() == RtcIceGatheringState::Complete {
                return Poll::Ready(());
            }
            gathered.1 = Some(cx.waker().clone());
            Poll::Pending
        });
        _ = n0_future::time::timeout(GATHER_WAIT, complete).await;
        self.pc.set_onicegatheringstatechange(None);
        match self.pc.local_description() {
            Some(description) => Ok(description.sdp()),
            None => Err(Error::WebRtc("no description".into())),
        }
    }

    async fn opened(&self) -> Result<(), Error> {
        poll_fn(|cx| {
            let mut state = self.state.borrow_mut();
            if let Some(ended) = state.received.ended() {
                return Poll::Ready(Err(match ended.clone() {
                    Ended::Closed => Error::Ended,
                    Ended::Failed(why) => Error::WebRtc(why),
                }));
            }
            if state.open {
                return Poll::Ready(Ok(()));
            }
            state.opener = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }
}

fn adopt(state: &Rc<RefCell<State>>, handlers: &Handlers, channel: RtcDataChannel) {
    channel.set_binary_type(RtcDataChannelType::Arraybuffer);
    handlers.attach(&channel);
    let mut state = state.borrow_mut();
    state.open = channel.ready_state() == RtcDataChannelState::Open;
    state.channel = Some(channel);
}

impl Drop for Link {
    fn drop(&mut self) {
        self.pc.set_oniceconnectionstatechange(None);
        self.pc.set_ondatachannel(None);
        if let Some(channel) = self.state.borrow_mut().channel.take() {
            Handlers::detach(&channel);
            channel.close();
        }
        self.pc.close();
    }
}

/// The data channel as a byte stream.
pub struct Connection(SendWrapper<Link>);

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        self.0.state.borrow_mut().received.poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut state = self.0.state.borrow_mut();
        if let Some(ended) = state.received.ended() {
            return Poll::Ready(Err(ended.clone().into()));
        }
        let Some(channel) = state.channel.clone() else {
            return Poll::Ready(Err(io::ErrorKind::NotConnected.into()));
        };
        let n = buf.len().min(MESSAGE);
        let now = n0_future::time::Instant::now();
        if !state
            .unsent
            .allows(now, channel.buffered_amount() as usize, n)
        {
            // the browser tells once there is room for one message: the
            // limit may have grown
            let low = state.unsent.limit() - MESSAGE;
            channel.set_buffered_amount_low_threshold(low as u32);
            state.writer = Some(cx.waker().clone());
            return Poll::Pending;
        }
        match channel.send_with_u8_array(&buf[..n]) {
            Ok(()) => Poll::Ready(Ok(n)),
            Err(e) => Poll::Ready(Err(io::Error::other(js(e)))),
        }
    }

    /// What is written is the browser's to deliver.
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut state = self.0.state.borrow_mut();
        if let Some(channel) = &state.channel {
            channel.close();
        }
        state.end(Ended::Closed);
        Poll::Ready(Ok(()))
    }
}
