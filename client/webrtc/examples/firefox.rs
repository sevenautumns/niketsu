//! The native side of `browser.sh`: serves the page and its WebAssembly,
//! carries the descriptions between the page and itself, and is the peer the
//! page meets. It fails when a check fails, the page reports one, or the run
//! takes too long.
//!
//! `firefox <folder of wasm-bindgen's output> <port> [<Mbit/s> <round trip in ms>]`
//!
//! With a link's speed and round trip, the two reach each other through a
//! link slowed to that, as `tests/wire/native.rs` has it, and the page's rates
//! are the link's.

#[cfg(not(target_arch = "wasm32"))]
#[path = "../tests/wire/harness/mod.rs"]
mod harness;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u64>().ok());
    let (Some(pkg), Some(port)) = (args.first(), number(1).and_then(|p| p.try_into().ok())) else {
        eprintln!(
            "firefox <folder of the page's WebAssembly> <port> [<Mbit/s> <round trip in ms>]"
        );
        return std::process::ExitCode::FAILURE;
    };
    let shape = number(2).zip(number(3)).map(|(mbit, rtt)| harness::Shape {
        bits_per_s: mbit as f64 * 1e6,
        delay: std::time::Duration::from_millis(rtt / 2),
        queue: std::time::Duration::from_millis(200),
    });
    match tokio::time::timeout(native::LIMIT, native::run(pkg.into(), port, shape)).await {
        Ok(Ok(())) => {
            println!("native: everything passed");
            std::process::ExitCode::SUCCESS
        }
        Ok(Err(why)) => {
            println!("native: FAILED: {why}");
            std::process::ExitCode::FAILURE
        }
        Err(_) => {
            println!("native: FAILED: not done in {:?}", native::LIMIT);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::net::SocketAddr;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use futures::{AsyncReadExt, AsyncWriteExt};
    use niketsu_webrtc::PendingOffer;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};

    use crate::harness::{
        Link, Peer, Seen, Shape, bytes, loopback_candidate, only_candidate, serve,
    };

    /// The page idles 30 s of it.
    pub const LIMIT: Duration = Duration::from_secs(150);

    const TEN_MB: usize = 10_000_000;

    /// More than a description, or a report, takes.
    const MAX_REQUEST: usize = 64 * 1024;

    type Result<T> = std::result::Result<T, String>;

    #[derive(Default)]
    struct Run {
        /// What the two reach each other through, if not directly.
        shape: Option<Shape>,
        /// The page is `a` of each, the native side `b`. The last one
        /// waits for the page's answer.
        links: Vec<Link>,
        /// The page's offer was answered by it.
        answered: Option<Peer>,
        /// It offered to the page, with the description it sent.
        offered: Option<(Peer, Option<(PendingOffer, String)>)>,
    }

    enum Reply {
        Text(&'static str, Vec<u8>),
        NotFound,
        /// Replied to, the run is over: whether it passed.
        Last(Result<()>),
    }

    pub async fn run(pkg: PathBuf, port: u16, shape: Option<Shape>) -> Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| e.to_string())?;
        let mut run = Run {
            shape,
            ..Run::default()
        };
        loop {
            let (mut socket, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let (line, body) = request(&mut socket).await?;
            let reply = run.handle(&pkg, &line, body).await?;
            let (kind, body, last) = match reply {
                Reply::Text(kind, body) => ("200 OK", (kind, body), None),
                Reply::NotFound => ("404 Not Found", ("text/plain", Vec::new()), None),
                Reply::Last(result) => ("200 OK", ("text/plain", Vec::new()), Some(result)),
            };
            let head = format!(
                "HTTP/1.1 {kind}\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.0,
                body.1.len()
            );
            _ = socket.write_all(head.as_bytes()).await;
            _ = socket.write_all(&body.1).await;
            _ = socket.shutdown().await;
            if let Some(result) = last {
                return match result {
                    Ok(()) => run.page_gone().await,
                    failed => failed,
                };
            }
        }
    }

    /// The request line and the body.
    async fn request(socket: &mut TcpStream) -> Result<(String, String)> {
        let mut got = Vec::new();
        let mut buf = [0; 4096];
        let end = loop {
            if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            let n = socket.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 || got.len() > MAX_REQUEST {
                return Err("a request without its end".into());
            }
            got.extend_from_slice(&buf[..n]);
        };
        let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
        let length: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .map(|n| n.trim().parse().map_err(|_| "a length that is none"))
            .transpose()?
            .unwrap_or(0);
        if length > MAX_REQUEST {
            return Err("a request too long".into());
        }
        while got.len() < end + length {
            let n = socket.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("a request without its body".into());
            }
            got.extend_from_slice(&buf[..n]);
        }
        let line = String::from_utf8_lossy(&got[..end]);
        let line = line.lines().next().unwrap_or_default().to_string();
        let body = String::from_utf8_lossy(&got[end..end + length]).into_owned();
        Ok((line, body))
    }

    /// A peer that answers the page's streams: echo, 10 MB from the page,
    /// 10 MB to it.
    fn peer() -> Peer {
        let peer = Peer::new();
        serve(&peer, "/echo", |mut s| async move {
            let mut buf = [0; 100];
            while s.read_exact(&mut buf).await.is_ok() && s.write_all(&buf).await.is_ok() {}
        });
        serve(&peer, "/up", |mut s| async move {
            let mut got = Vec::new();
            let verdict = match s.read_to_end(&mut got).await {
                Ok(_) if got == bytes(1, TEN_MB) => "whole".to_string(),
                Ok(_) => format!("{} bytes, not the ones sent", got.len()),
                Err(e) => e.to_string(),
            };
            _ = s.write_all(verdict.as_bytes()).await;
            _ = s.close().await;
        });
        serve(&peer, "/down", |mut s| async move {
            _ = s.write_all(&bytes(2, TEN_MB)).await;
            _ = s.close().await;
        });
        peer
    }

    impl Run {
        async fn handle(&mut self, pkg: &Path, line: &str, body: String) -> Result<Reply> {
            let text = |s: String| Ok(Reply::Text("text/plain", s.into_bytes()));
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            match path {
                "/" => Ok(Reply::Text(
                    "text/html",
                    include_bytes!("firefox/page.html").to_vec(),
                )),
                "/pkg/page.js" | "/pkg/page_bg.wasm" => {
                    let file = pkg.join(path.trim_start_matches("/pkg/"));
                    let kind = match path.ends_with(".js") {
                        true => "text/javascript",
                        false => "application/wasm",
                    };
                    let bytes = tokio::fs::read(&file).await.map_err(|e| e.to_string())?;
                    Ok(Reply::Text(kind, bytes))
                }
                "/report" => {
                    println!("page: {body}");
                    text(String::new())
                }
                "/fail" => Ok(Reply::Last(Err(format!("the page: {body}")))),
                "/answer" => {
                    let peer = peer();
                    self.bind().await;
                    let offer = self.through(&body, |link| link.for_a);
                    let answer = peer.control.answer(&offer).await;
                    let answer = answer.map_err(|e| format!("answering: {e}"))?;
                    self.start(&body, &answer);
                    self.answered = Some(peer);
                    text(self.through(&answer, |link| link.for_b))
                }
                "/leave" => {
                    let mut peer = self.answered.take().ok_or("left before it came")?;
                    expect_connected(&mut peer).await?;
                    drop(peer);
                    println!("native: left the page's offer");
                    text(String::new())
                }
                "/offer" => {
                    let peer = peer();
                    let (offer, pending) = peer.control.offer().await.map_err(|e| e.to_string())?;
                    self.bind().await;
                    let to_page = self.through(&offer, |link| link.for_b);
                    self.offered = Some((peer, Some((pending, offer))));
                    text(to_page)
                }
                "/accept" => {
                    let (_, pending) = self.offered.as_mut().ok_or("no offer")?;
                    let (pending, offer) = pending.take().ok_or("accepted twice")?;
                    self.start(&body, &offer);
                    let answer = self.through(&body, |link| link.for_a);
                    let addr = pending.accept(&answer).await;
                    let (peer, _) = self.offered.as_ref().ok_or("no offer")?;
                    peer.dial(addr.map_err(|e| format!("accepting: {e}"))?);
                    text(String::new())
                }
                "/leaving" => Ok(Reply::Last(Ok(()))),
                _ => Ok(Reply::NotFound),
            }
        }

        /// A link for the next meeting, if they meet through one.
        async fn bind(&mut self) {
            if self.shape.is_some() {
                self.links.push(Link::bind().await);
            }
        }

        /// The description, naming the end of the last link in place of
        /// its own addresses if there is one.
        fn through(&self, sdp: &str, end: fn(&Link) -> SocketAddr) -> String {
            match self.links.last() {
                Some(link) => only_candidate(sdp, end(link)),
                None => sdp.to_owned(),
            }
        }

        /// Starts the last link between the addresses the two described.
        fn start(&mut self, page: &str, native: &str) {
            if let (Some(link), Some(shape)) = (self.links.last_mut(), self.shape) {
                link.start(loopback_candidate(page), loopback_candidate(native), shape);
            }
        }

        /// The page is gone without a word: the connection to it ends.
        async fn page_gone(&mut self) -> Result<()> {
            let (mut peer, _) = self.offered.take().ok_or("no connection to leave")?;
            expect_connected(&mut peer).await?;
            let start = Instant::now();
            match peer.next().await {
                Seen::Closed(..) => {
                    println!(
                        "native: saw the page leave {:?} after it said so",
                        start.elapsed()
                    );
                    Ok(())
                }
                other => Err(format!("the page left, and then: {other:?}")),
            }
        }
    }

    async fn expect_connected(peer: &mut Peer) -> Result<()> {
        match peer.next().await {
            Seen::Connected(..) => Ok(()),
            other => Err(format!("not connected: {other:?}")),
        }
    }
}
