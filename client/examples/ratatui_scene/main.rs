//! The TUI on a scene that holds still, the one `iced_scene` shows in the
//! window: no mpv, no relay, and nothing changes unless you change it.
//! `SCENE` picks the state; `scene/mod.rs` lists them.
use anyhow::Result;
use niketsu_core::ui::UserInterfaceTrait;
use niketsu_ratatui::RatatuiUI;

#[path = "../scene/mod.rs"]
mod scene;

#[tokio::main]
async fn main() -> Result<()> {
    let picked = scene::picked();
    let (mut core, run) = RatatuiUI::create(scene::config(&picked));
    scene::show(&mut core, &picked);
    tokio::task::spawn(async move {
        loop {
            let _ = core.event().await;
        }
    });
    run.await
}
