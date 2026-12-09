//! What the playlist is told that an [`Action`] cannot say: which video
//! the pointer is on, where the dragged ones were dropped, which one came
//! from outside.

use std::path::Path;

use iced::Task;
use iced::widget::Id;
use iced::widget::scrollable::AbsoluteOffset;
use niketsu_core::playlist::Video;
use niketsu_core::ui::Action;
use tracing::debug;

use super::{FileInteraction, SCROLL};
use crate::message::{Message, MessageHandler};
use crate::view::ViewModel;

/// The pointer was pressed on a video. That picks it, and with Shift held
/// the videos from the picked one to it; a second press soon after the
/// first plays it.
#[derive(Debug, Clone)]
pub struct Press {
    pub video: Video,
}

impl MessageHandler for Press {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        debug!(video = ?self.video, "playlist video pressed");
        let extend = model.selects_several;
        match model.playlist_widget_state.press(&self.video, extend) {
            true => Action::Play.handle(model),
            false => Task::none(),
        }
    }
}

/// The press on a video was let go of, after a drag or without one.
#[derive(Debug, Clone)]
pub struct Release {
    pub dragged: bool,
}

impl MessageHandler for Release {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.playlist_widget_state.release(self.dragged);
        Task::none()
    }
}

/// What the pointer does to the playlist besides pressing a video: it
/// holds a file from outside over it, or has let go of everything.
#[derive(Debug, Clone)]
pub struct Interaction(pub FileInteraction);

impl MessageHandler for Interaction {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        debug!(interaction = ?self.0);
        model.playlist_widget_state.interaction(self.0);
        Task::none()
    }
}

/// The picked videos were dragged and dropped in front of the video that
/// is at `to`, or behind the last one. Only a drag says where a video goes.
#[derive(Debug, Clone)]
pub struct Dragged {
    pub to: usize,
}

impl MessageHandler for Dragged {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        let videos = model.playlist_widget_state.picked_videos();
        debug!(?videos, to = %self.to, "playlist videos dragged");
        // they lie together, from where the first of them is
        let playlist = model.model.playlist.get_inner_arc();
        if let Some(from) = videos.first().and_then(|first| playlist.find(first)) {
            model.model.move_videos(from..from + videos.len(), self.to);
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
        model.add_below_picked(vec![self.0]);
        Task::none()
    }
}

/// A playlist video was right-clicked: the menu of the picked videos
/// opens, and of this one alone if it is none of them.
#[derive(Debug, Clone)]
pub struct OpenContext {
    pub video: Video,
}

impl MessageHandler for OpenContext {
    fn handle(self, model: &mut ViewModel) -> Task<Message> {
        model.playlist_widget_state.open_menu(&self.video);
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
