//! What the playlist is told that an [`Action`](niketsu_core::ui::Action)
//! cannot say: which video the pointer is on, where a dragged one was
//! dropped, which one came from outside.

use std::path::Path;

use iced::Task;
use iced::widget::Id;
use iced::widget::scrollable::AbsoluteOffset;
use niketsu_core::playlist::Video;
use tracing::debug;

use super::{FileInteraction, SCROLL, VideoIndex};
use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

/// The pointer did something to a video, or let go of all of them.
#[derive(Debug, Clone)]
pub struct Interaction {
    pub video: Option<VideoIndex>,
    pub interaction: FileInteraction,
}

impl MessageHandler for Interaction {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        debug!(video = ?self.video, interaction = ?self.interaction);
        model
            .playlist_widget_state
            .file_interaction(self.video, self.interaction);
        Task::none()
    }
}

/// A video was dragged and dropped in front of the video that is at `to`,
/// or behind the last one. Only a drag says where a video goes.
#[derive(Debug, Clone)]
pub struct Dragged {
    pub video: Video,
    pub to: usize,
}

impl MessageHandler for Dragged {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        debug!(video = ?self.video, to = %self.to, "playlist video dragged");
        let playlist = model.model.playlist.get_inner_arc();
        if let Some(from) = playlist.find(&self.video) {
            model.model.move_videos(from..=from, self.to);
        }
        Task::none()
    }
}

/// A video comes from outside the window: a file dropped on it, or a name
/// or URL out of the clipboard.
#[derive(Debug, Clone)]
pub struct AddVideo(pub Video);

impl AddVideo {
    pub fn named(name: &str) -> Self {
        Self(Video::from(name))
    }

    /// The video a file is, by the name of the file.
    pub fn file(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        Some(Self::named(name))
    }
}

impl MessageHandler for AddVideo {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        debug!(video = ?self.0, "video added from outside");
        model.add_below_picked(self.0);
        Task::none()
    }
}

/// A playlist video was right-clicked: its menu opens.
#[derive(Debug, Clone)]
pub struct OpenContext {
    pub video: VideoIndex,
}

impl MessageHandler for OpenContext {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.playlist_widget_state.open_menu(self.video);
        Task::none()
    }
}

/// Scroll the playlist while a dragged entry hovers near the edge of
/// the visible area.
#[derive(Debug, Clone)]
pub struct AutoScroll {
    pub delta: f32,
}

impl MessageHandler for AutoScroll {
    fn handle(self, _: &mut ViewModel) -> Task<Message> {
        iced::widget::operation::scroll_by(
            Id::new(SCROLL),
            AbsoluteOffset {
                x: 0.0,
                y: self.delta,
            },
        )
    }
}
