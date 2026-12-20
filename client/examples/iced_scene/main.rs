//! The window of the iced front end on a scene that holds still: no mpv,
//! no relay, and nothing changes unless you change it. For looking at a
//! state of the window, or taking a picture of it. `SCENE` picks the
//! state; `scene/mod.rs` lists them.
use anyhow::Result;
use niketsu_iced::IcedUI;

#[path = "../scene/mod.rs"]
mod scene;

fn main() -> Result<()> {
    let picked = scene::picked();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        // what the user asks for goes nowhere: the scene holds still
        let (ui, shown, _asked) = scene::core(&picked);
        scene::show(&shown, &picked);
        IcedUI::start(ui).await
    })
}
