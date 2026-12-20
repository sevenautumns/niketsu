//! The TUI on a scene that holds still, the one `iced_scene` shows in the
//! window: no mpv, no relay, and nothing changes unless you change it.
//! `SCENE` picks the state; `scene/mod.rs` lists them.
use anyhow::Result;
use niketsu_ratatui::RatatuiUI;

#[path = "../scene/mod.rs"]
mod scene;

#[tokio::main]
async fn main() -> Result<()> {
    let picked = scene::picked();
    // what the user asks for goes nowhere: the scene holds still
    let (ui, shown, _asked) = scene::core(&picked);
    let tui = RatatuiUI::start(ui);
    tokio::pin!(tui);
    // Of the state it starts with the TUI takes who the user is, and the
    // playlist and the library as core changes them. So it starts first:
    // polled once, it has taken that state, and the scene is a change.
    tokio::select! {
        biased;
        ended = &mut tui => return ended,
        () = std::future::ready(()) => {}
    }
    scene::show(&shown, &picked);
    tui.await
}
