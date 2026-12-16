//! The window of the iced front end on a scene that holds still: no mpv,
//! no relay, and nothing changes unless you change it. For looking at a
//! state of the window, or taking a picture of it. `SCENE` picks the
//! state; `scene/mod.rs` lists them.
use anyhow::Result;
use niketsu_core::ui::UserInterfaceTrait;
use niketsu_iced::IcedUI;

#[path = "../scene/mod.rs"]
mod scene;

fn main() -> Result<()> {
    let picked = scene::picked();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let (mut core, run) = IcedUI::create(scene::config(&picked));
        scene::show(&mut core, &picked);
        tokio::task::spawn(async move {
            loop {
                let _ = core.event().await;
            }
        });
        run.await
    })
}
