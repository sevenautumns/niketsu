//! A video that one peer has on disk and others stream from it.

use niketsu_core::file_database::FileEntry;
use niketsu_core::playlist::Video;
use niketsu_core::ui;

use crate::{Peer, eventually};

/// The video "ep1" as a file on disk: several chunks long, the last of them
/// not a full one.
pub struct Episode {
    dir: tempfile::TempDir,
    /// What the file holds.
    pub content: Vec<u8>,
}

impl Episode {
    pub fn on_disk() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let content: Vec<u8> = (0..1_300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.path().join("ep1"), &content).unwrap();
        Self { dir, content }
    }

    /// The file database of a peer that has the episode.
    pub fn files(&self) -> Vec<FileEntry> {
        vec![FileEntry::new(
            "ep1".into(),
            self.dir.path().join("ep1"),
            None,
        )]
    }

    /// `provider` shares the selected episode, `viewer` requests it and
    /// reads it like its player would.
    pub async fn stream(&self, provider: &Peer, viewer: &Peer) {
        provider.ui.act(ui::FileShareChange {});
        self.request(provider, viewer).await;
        let received = viewer.read_stream().await.unwrap();
        assert_eq!(received.len(), self.content.len());
        assert!(received == self.content, "the stream differs from the file");
    }

    /// `viewer` sees `provider` offering the selected episode and requests
    /// it, which gives its player the stream.
    pub async fn request(&self, provider: &Peer, viewer: &Peer) {
        eventually(
            "the viewer sees the provider offering its selection",
            || {
                viewer.ui.state().playing_video == Some(Video::from("ep1"))
                    && viewer.ui.state().offering() == [provider.name()]
            },
        )
        .await;

        viewer.ui.act(ui::FileRequest {});
        eventually("the viewer's player is given the stream", || {
            viewer.player.state().source.is_some()
        })
        .await;
    }
}
