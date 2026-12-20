//! The page `browser.sh` opens in Firefox: a swarm over the transport, which
//! meets the native peer of `examples/firefox.rs` twice, once offering and
//! once answering. `signal(kind, body)` posts to that peer and gives its
//! reply; what the page sees it reports there too.

#![cfg(target_arch = "wasm32")]

#[path = "../tests/wire/harness/bytes.rs"]
mod bytes;

use std::cell::Cell;
use std::pin::pin;
use std::time::Duration;

use bytes::bytes;
use futures::channel::mpsc;
use futures::future::{Either, select};
use futures::{AsyncReadExt, AsyncWriteExt, SinkExt, StreamExt};
use js_sys::{Function, Promise};
use libp2p::core::Transport;
use libp2p::core::upgrade::Version;
use libp2p::swarm::{ConnectionId, SwarmEvent};
use libp2p::{Multiaddr, PeerId, StreamProtocol, SwarmBuilder, noise, yamux};
use n0_future::time::Instant;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

const TEN_MB: usize = 10_000_000;

type Result<T> = std::result::Result<T, String>;

enum Seen {
    Connected(PeerId, ConnectionId),
    Closed(ConnectionId),
    Failed(String),
}

struct Page {
    signal: Function,
    streams: libp2p_stream::Control,
    control: niketsu_webrtc::Control,
    dials: mpsc::UnboundedSender<Multiaddr>,
    seen: mpsc::UnboundedReceiver<Seen>,
}

#[wasm_bindgen]
pub async fn run(signal: Function) -> std::result::Result<(), JsValue> {
    let page = Page::new(signal).map_err(|e| JsValue::from_str(&e))?;
    page.run().await.map_err(|e| JsValue::from_str(&e))
}

impl Page {
    fn new(signal: Function) -> Result<Self> {
        let (transport, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());
        let builder = SwarmBuilder::with_new_identity()
            .with_wasm_bindgen()
            .with_other_transport(|key| {
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(
                    transport
                        .upgrade(Version::V1Lazy)
                        .authenticate(noise::Config::new(key)?)
                        .multiplex(yamux::Config::default()),
                )
            })
            .map_err(|e| e.to_string())?;
        let Ok(builder) = builder.with_behaviour(|_| libp2p_stream::Behaviour::new());
        let mut swarm = builder
            .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(120)))
            .build();
        let streams = swarm.behaviour().new_control();
        let (dials, mut to_dial) = mpsc::unbounded::<Multiaddr>();
        let (mut tell, seen) = mpsc::unbounded();
        spawn_local(async move {
            loop {
                let event = futures::select! {
                    addr = to_dial.select_next_some() => match swarm.dial(addr) {
                        Ok(()) => continue,
                        Err(e) => Err(e.to_string()),
                    },
                    event = swarm.select_next_some() => Ok(event),
                };
                let seen = match event {
                    Err(e) => Seen::Failed(e),
                    Ok(SwarmEvent::ConnectionEstablished {
                        peer_id,
                        connection_id,
                        ..
                    }) => Seen::Connected(peer_id, connection_id),
                    Ok(SwarmEvent::ConnectionClosed { connection_id, .. }) => {
                        Seen::Closed(connection_id)
                    }
                    Ok(SwarmEvent::OutgoingConnectionError { error, .. }) => {
                        Seen::Failed(error.to_string())
                    }
                    Ok(SwarmEvent::IncomingConnectionError { error, .. }) => {
                        Seen::Failed(format!("{error:?}"))
                    }
                    Ok(_) => continue,
                };
                if tell.send(seen).await.is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            signal,
            streams,
            control,
            dials,
            seen,
        })
    }

    async fn signal(&self, kind: &str, body: &str) -> Result<String> {
        let reply = self
            .signal
            .call2(&JsValue::NULL, &kind.into(), &body.into())
            .map_err(|e| format!("{e:?}"))?;
        let reply = JsFuture::from(Promise::from(reply))
            .await
            .map_err(|e| format!("{e:?}"))?;
        reply.as_string().ok_or_else(|| "no text".into())
    }

    async fn report(&self, what: &str) -> Result<()> {
        self.signal("report", what).await.map(drop)
    }

    async fn next(&mut self) -> Result<Seen> {
        let next = n0_future::time::timeout(Duration::from_secs(20), self.seen.next());
        match next.await {
            Ok(Some(seen)) => Ok(seen),
            Ok(None) => Err("the swarm stopped".into()),
            Err(_) => Err("nothing happened for 20 s".into()),
        }
    }

    async fn connected(&mut self) -> Result<(PeerId, ConnectionId)> {
        match self.next().await? {
            Seen::Connected(peer, id) => Ok((peer, id)),
            Seen::Closed(_) => Err("closed, not connected".into()),
            Seen::Failed(why) => Err(why),
        }
    }

    async fn run(mut self) -> Result<()> {
        // the page offers and dials
        let start = Instant::now();
        let (offer, pending) = self.control.offer().await.map_err(|e| e.to_string())?;
        let answer = self.signal("answer", &offer).await?;
        let addr = pending.accept(&answer).await.map_err(|e| e.to_string())?;
        self.dials.unbounded_send(addr).map_err(|e| e.to_string())?;
        let (peer, connection) = self.connected().await?;
        self.report(&format!("offered: connected in {:?}", start.elapsed()))
            .await?;
        self.carry(peer).await?;
        self.signal("leave", "").await?;
        match self.next().await? {
            Seen::Closed(id) if id == connection => self.report("left: the page saw it").await?,
            _ => return Err("the native side left, unseen".into()),
        }

        // the native side offers and dials
        let start = Instant::now();
        let offer = self.signal("offer", "").await?;
        let answer = self
            .control
            .answer(&offer)
            .await
            .map_err(|e| e.to_string())?;
        self.signal("accept", &answer).await?;
        let (peer, _) = self.connected().await?;
        self.report(&format!("answered: connected in {:?}", start.elapsed()))
            .await?;
        self.carry(peer).await?;
        n0_future::time::sleep(Duration::from_secs(30)).await;
        self.echo(peer).await?;
        self.report("idle 30 s: still there").await
    }

    async fn open(&self, peer: PeerId, name: &'static str) -> Result<libp2p::Stream> {
        let mut streams = self.streams.clone();
        let protocol = StreamProtocol::new(name);
        streams
            .open_stream(peer, protocol)
            .await
            .map_err(|e| format!("{name}: {e}"))
    }

    /// Echo, then 10 MB each way, echoing beside them.
    async fn carry(&self, peer: PeerId) -> Result<()> {
        self.echo(peer).await?;
        let io = |e: std::io::Error| e.to_string();

        let start = Instant::now();
        let up = async {
            let mut up = self.open(peer, "/up").await?;
            up.write_all(&bytes(1, TEN_MB)).await.map_err(io)?;
            up.close().await.map_err(io)?;
            let mut verdict = String::new();
            up.read_to_string(&mut verdict).await.map_err(io)?;
            match verdict == "whole" {
                true => Ok(()),
                false => Err(format!("up: {verdict}")),
            }
        };
        let worst = self.beside(peer, up).await?;
        let up = format!("10 MB up, whole: {}, echo {worst:?} at worst", rate(start));
        self.report(&up).await?;

        let start = Instant::now();
        let down = async {
            let mut down = self.open(peer, "/down").await?;
            let mut got = Vec::new();
            down.read_to_end(&mut got).await.map_err(io)?;
            match got == bytes(2, TEN_MB) {
                true => Ok(()),
                false => Err(format!("down: {} bytes, not the ones sent", got.len())),
            }
        };
        let worst = self.beside(peer, down).await?;
        let down = format!(
            "10 MB down, whole: {}, echo {worst:?} at worst",
            rate(start)
        );
        self.report(&down).await
    }

    /// Echoes while `work` runs: the longest an echo took.
    async fn beside(
        &self,
        peer: PeerId,
        work: impl Future<Output = Result<()>>,
    ) -> Result<Duration> {
        let mut echo = self.open(peer, "/echo").await?;
        let worst = Cell::new(Duration::ZERO);
        let echoing = async {
            loop {
                let start = Instant::now();
                let mut back = [0; 100];
                let round = async {
                    echo.write_all(&[1; 100]).await?;
                    echo.read_exact(&mut back).await
                };
                if let Err(e) = round.await {
                    return e.to_string();
                }
                worst.set(worst.get().max(start.elapsed()));
                n0_future::time::sleep(Duration::from_millis(50)).await;
            }
        };
        match select(pin!(work), pin!(echoing)).await {
            Either::Left((done, _)) => done.map(|()| worst.get()),
            Either::Right((failed, _)) => Err(format!("echo: {failed}")),
        }
    }

    async fn echo(&self, peer: PeerId) -> Result<()> {
        let io = |e: std::io::Error| e.to_string();
        let mut echo = self.open(peer, "/echo").await?;
        let mut worst = Duration::ZERO;
        for round in 0..20u8 {
            let start = Instant::now();
            let sent = [round; 100];
            echo.write_all(&sent).await.map_err(io)?;
            let mut back = [0; 100];
            echo.read_exact(&mut back).await.map_err(io)?;
            if back != sent {
                return Err("echo: other bytes came back".into());
            }
            worst = worst.max(start.elapsed());
        }
        self.report(&format!("echo: 20 rounds, worst {worst:?}"))
            .await
    }
}

fn rate(start: Instant) -> String {
    let mbit = TEN_MB as f64 * 8.0 / start.elapsed().as_secs_f64() / 1e6;
    format!("{mbit:.0} Mbit/s")
}
