//! A relay that takes WebSockets, and two users on desktops in a room of it:
//! what a page meets in `client/ffi/browser.sh`. `desk <websocket port>`:
//! alice hosts the room `e2e` (password `secret`) and bob is in it, both with
//! the videos `ep1.webm` and `ep2.webm` by name. It prints `READY`, and then
//! reads what alice does, a line each, and answers each with how alice and
//! bob are, a line each:
//!
//! - `select`: adds the two videos and plays the first
//! - `say <line>`: writes a line into the chat
//! - `play`, `pause`, `seek <seconds>`: in the player
//! - `state`: nothing

use std::time::Duration;

use niketsu_core::playlist::Video;
use niketsu_core::ui::{PlaylistChange, VideoChange};
use niketsu_testlab::{Net, Peer, Relay};
use tokio::io::{AsyncBufReadExt, BufReader};

const VIDEOS: [&str; 2] = ["ep1.webm", "ep2.webm"];

fn shown(peer: &Peer) -> String {
    let (ui, player) = (peer.ui.state(), peer.player.state());
    let playing = ui.playing_video.as_ref().map(|video| video.as_str());
    format!(
        "{} users={} playlist={} playing={} paused={} pos={:.1} chat={:?}",
        peer.name(),
        ui.user_names().join(","),
        ui.playlist.len(),
        playing.unwrap_or_default(),
        player.paused,
        player.position.as_secs_f64(),
        ui.messages,
    )
}

#[tokio::main]
async fn main() {
    let websocket = std::env::args().nth(1).and_then(|port| port.parse().ok());
    let websocket = websocket.expect("desk <websocket port>");
    let net = Net::loopback_with(move || Relay::taking_websockets(websocket)).await;
    let alice = net.home().desktop("alice", &VIDEOS).await.hosting().await;
    let bob = net.home().desktop("bob", &VIDEOS).await;
    println!("READY");
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let (does, what) = line.split_once(' ').unwrap_or((&line, ""));
        match does {
            "select" => {
                let videos = VIDEOS.map(Video::from).into_iter().collect();
                alice.ui.act(PlaylistChange::Add {
                    videos,
                    after: None,
                });
                let video = Video::from(VIDEOS[0]);
                alice.ui.act(VideoChange { video });
            }
            "say" => alice.ui.say(what),
            "play" => alice.player.start(),
            "pause" => alice.player.pause(),
            "seek" => match what.parse() {
                Ok(seconds) => alice.player.seek(Duration::from_secs_f64(seconds)),
                Err(error) => eprintln!("seek <seconds>: {error}"),
            },
            _ => {}
        }
        println!("{}", shown(&alice));
        println!("{}", shown(&bob));
    }
}
