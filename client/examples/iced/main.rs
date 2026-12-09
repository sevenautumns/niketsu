use anyhow::Result;
use core_mock::CoreMock;
use niketsu_core::config::Config;
use niketsu_iced::IcedUI;

#[path = "../core_mock.rs"]
mod core_mock;

/// The window of the iced front end on a mock core: no mpv, no relay.
/// winit wants the main thread, so the runtime is built by hand and the
/// window runs on the thread that started the process.
fn main() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let config = Config::default();
        let (iced, run) = IcedUI::create(config);
        let core = CoreMock::new(iced);
        tokio::task::spawn(core.run());
        run.await
    })
}
