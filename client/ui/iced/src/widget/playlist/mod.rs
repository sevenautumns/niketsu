use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::advanced::widget::Operation;
use iced::keyboard::Key;
use iced::keyboard::key::Named;
use iced::mouse::Cursor;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Container, button, row, text};
use iced::{Alignment, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Action, PlaylistRow, Tone};
use tracing::trace;

use self::message::*;
use crate::message::Message;
use crate::styling::{self, space as gap, text_size, width};

pub mod message;

// TODO make configurable
pub const MAX_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
/// The space between two rows, which the line of a drag is drawn into.
const BETWEEN_ROWS: f32 = gap::XS;
/// The middle of something is half of it.
const HALF: f32 = 0.5;

/// How far the cursor has to travel from the press before it counts as
/// a drag (shows the insert hint, moves the entry on release).
const DRAG_THRESHOLD: f32 = 5.0;
/// Height of the zones at the top and bottom of the visible playlist
/// that trigger autoscrolling while dragging.
const AUTOSCROLL_EDGE: f32 = 30.0;
/// Maximum autoscroll speed in pixels per frame.
const AUTOSCROLL_SPEED: f32 = 8.0;

/// The id of what the playlist scrolls in.
pub const SCROLL: &str = "playlist";

/// The menu of a playlist video, opened by a right click on it.
pub fn context_view(state: &PlaylistWidgetState) -> Element<'_, Message> {
    let video = state
        .context
        .as_ref()
        .map(|v| v.video.as_str())
        .unwrap_or_default();
    let wide = |action: Action| button(text(action.label()).width(Length::Fill).center());
    let play_button = wide(Action::Play)
        .style(styling::primary)
        .on_press(Action::Play.into())
        .width(Length::Fill);
    let remove_button = wide(Action::Remove)
        .style(styling::destructive)
        .on_press(Action::Remove.into())
        .width(Length::Fill);
    let close_button = button(Action::Back.label())
        .style(styling::plain)
        .on_press(Action::Back.into());
    let top_row = row!(text(video).width(Length::Fill), close_button)
        .spacing(gap::S)
        .align_y(Alignment::Center);
    let base = Column::new()
        .push(top_row)
        .push(play_button)
        .push(remove_button)
        .spacing(gap::S)
        .padding(gap::M)
        .width(width::MENU);

    Container::new(base).style(styling::modal).into()
}

/// A video of the playlist as core describes it: the mark of the playing
/// one, the name, and at the end of the row what core notes about it. A
/// name too long for the row is cut, so that the note is read.
fn video<'a>(row: &'a PlaylistRow, picked: bool) -> Element<'a, Message> {
    let playing = match row.playing {
        true => PlaylistRow::PLAYING,
        false => "",
    };
    // A slot of its own, so that no name moves when another video plays.
    let mark = text(playing)
        .width(text_size::BODY)
        .center()
        .style(styling::tone(Tone::Accent));
    let name = text(row.name.as_str())
        .wrapping(Wrapping::None)
        .style(styling::tone(row.tone()));
    let mut line = row![mark, Container::new(name).width(Length::Fill).clip(true)]
        .spacing(gap::S)
        .align_y(Alignment::Center);
    if let Some((note, tone)) = row.note() {
        line = line.push(
            text(note)
                .wrapping(Wrapping::None)
                .style(styling::tone(tone)),
        );
    }
    button(line)
        .clip(true)
        .padding(gap::XS)
        .width(Length::Fill)
        .style(styling::list_row(picked))
        .into()
}

pub struct PlaylistWidget<'a> {
    base: Element<'a, Message>,
    state: &'a PlaylistWidgetState,
}

impl<'a> PlaylistWidget<'a> {
    pub fn new(state: &'a PlaylistWidgetState) -> Self {
        let rows = state.playlist.iter().zip(&state.rows).map(|(name, row)| {
            let picked = state.selected.as_ref().is_some_and(|s| name.eq(&s.video));
            video(row, picked)
        });

        Self {
            state,
            base: Column::with_children(rows)
                .spacing(BETWEEN_ROWS)
                .width(Length::Fill)
                .clip(true)
                .into(),
        }
    }

    fn closest_index(
        &self,
        layout: iced::advanced::layout::Layout<'_>,
        cursor_position: Point,
    ) -> Option<Index> {
        let files = layout.children();
        let mut closest = (f32::INFINITY, Index::default());
        // The insertion slots are the top edges of the rows plus one
        // below the last row; compare vertical distance only, so a
        // cursor near the right edge of a row doesn't snap elsewhere.
        for (i, layout) in files.enumerate() {
            let dist = (layout.position().y - cursor_position.y).abs();
            if dist < closest.0 {
                closest.0 = dist;
                closest.1.index = i;
                closest.1.position = layout.position();
            }
        }
        if let Some(l) = layout.children().last() {
            let mut bottom = l.position();
            bottom.y += l.bounds().height;
            let dist = (bottom.y - cursor_position.y).abs();
            if dist < closest.0 {
                closest.0 = dist;
                closest.1.index = self.state.playlist.len();
                closest.1.position = bottom;
            }
        }
        // If no index was found return None
        if closest.0.is_infinite() {
            return None;
        }
        // If we are below or above the selected file, dont send an index
        if let FileInteraction::Pressing(_) = self.state.interaction
            && let Some(sele) = &self.state.selected
        {
            if let Some(clos) = self.state.playlist.get(closest.1.index.saturating_sub(1))
                && clos.eq(&sele.video)
            {
                return None;
            }
            if let Some(clos) = self.state.playlist.get(closest.1.index)
                && clos.eq(&sele.video)
            {
                return None;
            }
        }
        Some(closest.1)
    }

    fn file_at_position(
        &self,
        layout: iced::advanced::Layout<'_>,
        cursor_position: Point,
    ) -> Option<VideoIndex> {
        let files = self.state.playlist.iter().zip(layout.children());
        for (index, (file, lay)) in files.enumerate() {
            if lay.bounds().contains(cursor_position) {
                return Some(VideoIndex {
                    index,
                    video: file.clone(),
                });
            }
        }

        None
    }

    fn pressed(
        &self,
        layout: iced::advanced::Layout<'_>,
        cursor_position: Point,
        shell: &mut iced::advanced::Shell<'_, Message>,
    ) {
        if let Some(file) = self.file_at_position(layout, cursor_position) {
            // if let Some(i) = self.state.file_index(&file) {
            let interaction = FileInteraction::Pressing(Instant::now());
            shell.publish(
                Interaction {
                    video: Some(file.clone()),
                    interaction,
                }
                .into(),
            );

            if let Some(prev_file) = &self.state.selected
                && let FileInteraction::Released(when) = self.state.interaction
                && file.eq(prev_file)
                && when.elapsed() < MAX_DOUBLE_CLICK_INTERVAL
            {
                // the press before this message has picked the video
                shell.publish(Action::Play.into());
            }
        }
    }

    fn released(
        &self,
        file: Option<PathBuf>,
        dragged: bool,
        state: &InnerState,
        layout: iced::advanced::layout::Layout<'_>,
        shell: &mut iced::advanced::Shell<'_, Message>,
    ) {
        match &self.state.interaction {
            FileInteraction::PressingExternal => {
                if let Some(video) = file.as_deref().and_then(AddVideo::file) {
                    shell.publish(video.into());
                }
                shell.publish(
                    Interaction {
                        video: self.state.selected.clone(),
                        interaction: FileInteraction::None,
                    }
                    .into(),
                );
            }
            FileInteraction::Pressing(_) => {
                if dragged
                    && let Some(Index { index: to, .. }) =
                        self.closest_index(layout, state.cursor_position)
                    && let Some(file) = &self.state.selected
                {
                    shell.publish(
                        Dragged {
                            video: file.clone().video,
                            to,
                        }
                        .into(),
                    )
                }
                shell.publish(
                    Interaction {
                        video: self.state.selected.clone(),
                        interaction: FileInteraction::Released(Instant::now()),
                    }
                    .into(),
                )
            }
            FileInteraction::Released(_) => {
                shell.publish(
                    Interaction {
                        video: self.state.selected.clone(),
                        interaction: FileInteraction::None,
                    }
                    .into(),
                );
            }
            FileInteraction::None => (),
        }
    }

    /// Whether a pressed entry has been dragged past [`DRAG_THRESHOLD`].
    fn drag_active(&self, inner: &InnerState) -> bool {
        self.state.interaction.is_press()
            && inner
                .press_position
                .is_some_and(|origin| origin.distance(inner.cursor_position) > DRAG_THRESHOLD)
    }
}

impl iced::advanced::Widget<Message, Theme, Renderer> for PlaylistWidget<'_> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<InnerState>()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(InnerState::default())
    }

    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.base
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        state: &iced::advanced::widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(
            &state.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        // Draw insert hint
        let inner_state = state.state.downcast_ref::<InnerState>();
        if self.drag_active(inner_state)
            && let Some(Index { position: pos, .. }) =
                self.closest_index(layout, inner_state.cursor_position)
        {
            // The line lies in the middle of the space between two rows.
            let pos = Point {
                y: pos.y - (BETWEEN_ROWS + styling::BORDER) * HALF,
                ..pos
            };
            let line = Size::new(layout.bounds().width, styling::BORDER);
            iced::advanced::Renderer::fill_quad(
                renderer,
                iced::advanced::renderer::Quad {
                    bounds: Rectangle::new(pos, line),
                    ..Default::default()
                },
                styling::insert_hint(theme),
            );
        }
    }

    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.base)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.base))
    }

    fn operate(
        &mut self,
        state: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.base
            .as_widget_mut()
            .operate(&mut state.children[0], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        state: &iced::advanced::widget::Tree,
        layout: iced::advanced::layout::Layout<'_>,
        cursor: Cursor,
        viewport: &iced::Rectangle,
        renderer: &Renderer,
    ) -> iced::mouse::Interaction {
        let inner_state = state.state.downcast_ref::<InnerState>();
        if self.drag_active(inner_state) || self.state.interaction.is_press_extern() {
            return iced::mouse::Interaction::Grabbing;
        }

        self.base.as_widget().mouse_interaction(
            &state.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn update(
        &mut self,
        state: &mut iced::advanced::widget::Tree,
        event: &Event,
        layout: iced::advanced::Layout<'_>,
        cursor: Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &iced::Rectangle,
    ) {
        let inner_state = state.state.downcast_mut::<InnerState>();

        // Workaround for if we touch the overlay
        if let Cursor::Available(cursor_position) = cursor {
            inner_state.cursor_position = cursor_position;
        }

        match &event {
            // Widgets earlier in the tree (e.g. a focused chat input)
            // may have captured the key press already; leave it alone.
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
                if !shell.is_event_captured() =>
            {
                // TODO arrow keys
                if modifiers.is_empty() && *key == Key::Named(Named::Delete) {
                    shell.publish(Action::Remove.into());
                }
                if modifiers.command() && key.as_ref() == Key::Character("v") {
                    shell.publish(Action::AddFromClipboard.into());
                }
            }
            iced::Event::Mouse(event) => match event {
                iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left) => {
                    if let Cursor::Available(cursor_position) = cursor {
                        inner_state.press_position = Some(cursor_position);
                        self.pressed(layout, cursor_position, shell)
                    }
                }
                iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left) => {
                    let dragged = self.drag_active(inner_state);
                    inner_state.press_position = None;
                    self.released(None, dragged, inner_state, layout, shell)
                }
                iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right) => {
                    if let Cursor::Available(cursor_position) = cursor
                        && let Some(file) = self.file_at_position(layout, cursor_position)
                    {
                        shell.publish(OpenContext { video: file }.into());
                    }
                }
                _ => {}
            },
            iced::Event::Touch(t) => match t {
                iced::touch::Event::FingerPressed { id: _, position } => {
                    inner_state.press_position = Some(*position);
                    self.pressed(layout, *position, shell)
                }
                iced::touch::Event::FingerLifted { id: _, position: _ } => {
                    let dragged = self.drag_active(inner_state);
                    inner_state.press_position = None;
                    self.released(None, dragged, inner_state, layout, shell)
                }
                _ => {}
            },
            iced::Event::Window(event) => match event {
                iced::window::Event::FileHovered(_)
                    if !self.state.interaction.is_press_extern() =>
                {
                    shell.publish(
                        Interaction {
                            video: self.state.selected.clone(),
                            interaction: FileInteraction::PressingExternal,
                        }
                        .into(),
                    )
                }
                iced::window::Event::FileDropped(file) => {
                    trace!(?file, "file dropped");
                    self.released(Some(file.clone()), false, inner_state, layout, shell)
                }
                iced::window::Event::FilesHoveredLeft => shell.publish(
                    Interaction {
                        video: self.state.selected.clone(),
                        interaction: FileInteraction::None,
                    }
                    .into(),
                ),
                // Scroll the surrounding Scrollable while a dragged
                // entry hovers near the edge of the visible area.
                iced::window::Event::RedrawRequested(_) if self.drag_active(inner_state) => {
                    let cursor_y = inner_state.cursor_position.y;
                    let top = viewport.y + AUTOSCROLL_EDGE;
                    let bottom = viewport.y + viewport.height - AUTOSCROLL_EDGE;
                    let overshoot = if cursor_y < top {
                        cursor_y - top
                    } else if cursor_y > bottom {
                        cursor_y - bottom
                    } else {
                        0.0
                    };
                    if overshoot != 0.0 {
                        let delta =
                            (overshoot / AUTOSCROLL_EDGE).clamp(-1.0, 1.0) * AUTOSCROLL_SPEED;
                        shell.publish(AutoScroll { delta }.into());
                    }
                }
                _ => {}
            },
            _ => {}
        }

        self.base.as_widget_mut().update(
            &mut state.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        // While a video is dragged the line that shows where it lands
        // follows the pointer, and the playlist scrolls at its edges: both
        // need the next frame. At rest nothing asks for one; asked for on
        // every event, each redraw asked for the next.
        if self.drag_active(inner_state) {
            shell.request_redraw();
        }
    }

    fn overlay<'b>(
        &'b mut self,
        state: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &Renderer,
        rectangle: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, Renderer>> {
        self.base.as_widget_mut().overlay(
            &mut state.children[0],
            layout,
            renderer,
            rectangle,
            translation,
        )
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct InnerState {
    cursor_position: iced::Point,
    /// Where the current press started; used for the drag threshold.
    press_position: Option<iced::Point>,
}

#[derive(Debug, Default, Clone)]
pub struct PlaylistWidgetState {
    /// The videos of the playlist, as core has them.
    playlist: Playlist,
    /// The playlist as core describes it, a row for a video of `playlist`.
    rows: Vec<PlaylistRow>,
    /// The picked video: the one last pressed.
    selected: Option<VideoIndex>,
    interaction: FileInteraction,
    /// The video whose menu is open.
    context: Option<VideoIndex>,
}

#[derive(Debug, Clone, Default)]
pub enum FileInteraction {
    PressingExternal,
    Pressing(Instant),
    Released(Instant),
    #[default]
    None,
}

impl FileInteraction {
    pub fn is_press_extern(&self) -> bool {
        matches!(self, FileInteraction::PressingExternal)
    }
    pub fn is_press(&self) -> bool {
        matches!(self, FileInteraction::Pressing(_))
    }
}

impl PlaylistWidgetState {
    /// Shows the playlist as core has it and describes it. A picked video
    /// stays picked wherever it is now, unless it is gone.
    pub fn show(&mut self, playlist: Playlist, rows: Vec<PlaylistRow>) {
        let still_there = |video: &VideoIndex| {
            let index = playlist.find(&video.video)?;
            Some(VideoIndex {
                index,
                video: video.video.clone(),
            })
        };
        self.selected = self.selected.as_ref().and_then(still_there);
        self.context = self.context.as_ref().and_then(still_there);
        if self.selected.is_none() && !self.interaction.is_press_extern() {
            self.interaction = FileInteraction::None;
        }
        self.playlist = playlist;
        self.rows = rows;
    }

    pub fn rows(&self) -> &[PlaylistRow] {
        &self.rows
    }

    pub fn file_interaction(&mut self, video: Option<VideoIndex>, interaction: FileInteraction) {
        self.selected = video;
        self.interaction = interaction;
    }

    /// Where the picked video is in the playlist.
    pub fn picked(&self) -> Option<usize> {
        self.selected.as_ref().map(|picked| picked.index)
    }

    pub fn picked_video(&self) -> Option<Video> {
        self.selected.as_ref().map(|picked| picked.video.clone())
    }

    pub fn open_menu(&mut self, video: VideoIndex) {
        self.context = Some(video);
    }

    pub fn menu_open(&self) -> bool {
        self.context.is_some()
    }

    pub fn close_menu(&mut self) {
        self.context = None;
    }

    /// The video whose menu is open, which closes the menu.
    pub fn take_menu(&mut self) -> Option<Video> {
        self.context.take().map(|video| video.video)
    }
}

impl<'a> From<PlaylistWidget<'a>> for Element<'a, Message> {
    fn from(table: PlaylistWidget<'a>) -> Self {
        Element::new(table)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoIndex {
    pub index: usize,
    pub video: Video,
}

/// A place between two videos, where a dragged one can be dropped.
#[derive(Default)]
struct Index {
    /// The video the place is in front of, as the playlist counts them
    /// now; its length for the place behind the last.
    index: usize,
    position: Point,
}
