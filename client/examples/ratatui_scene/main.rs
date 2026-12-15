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
    let (ui, _shown, _asked) = scene::show(&picked);
    RatatuiUI::start(ui).await
}
