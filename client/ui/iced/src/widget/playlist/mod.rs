use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::advanced::widget::Operation;
use iced::mouse::Cursor;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Container, Id, row, text};
use iced::{
    Alignment, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, border,
};
use niketsu_core::playlist::{Playlist, Video};
use niketsu_core::ui::{Action, PlaylistRow, Selection, Tone, video_count};
use tracing::trace;

use self::message::*;
use crate::message::Message;
use crate::perform::Place;
use crate::styling::{self, space as gap, text_size, width};
use crate::widget::control::{control, row as row_button};
use crate::widget::operation::List;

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
/// The playlist as a list the keys move in.
pub const LIST: List = List {
    scroll: SCROLL,
    reached: "playlist_reached",
};

/// The playlist, scrolled to show the playing video. Its row is found by
/// an id of its own, unless the cursor's row is the playing one.
pub const PLAYING: List = List {
    scroll: SCROLL,
    reached: "playlist_playing",
};

/// The menu of the picked videos, opened by a right click on one of them.
/// It says what it is about: one video by its name, several by how many
/// they are. One video is played, so several have nothing to play.
pub fn context_view(state: &PlaylistWidgetState) -> Element<'_, Message> {
    let only = state.only_picked();
    let about = match only {
        Some(video) => text(video.as_str()),
        None => text(video_count(state.picked_videos().len())),
    };
    let place = Place::VideoMenu;
    let play_button = control(Action::Play, place)
        .wide()
        .style(styling::primary)
        .enabled(only.is_some());
    let remove_button = control(Action::Remove, place)
        .wide()
        .style(styling::destructive);
    let top_row = row!(about.width(Length::Fill), control(Action::Back, place))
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
///
/// Every row has a container, so that no row is another widget when a key
/// reaches it: the `reached` one is found by its id, to be scrolled to.
fn video<'a>(row: &'a PlaylistRow, picked: bool, reached: bool) -> Element<'a, Message> {
    let playing = match row.playing {
        true => PlaylistRow::PLAYING,
        false => "",
    };
    // A slot of its own, so that no name moves when another video plays.
    let mark = text(playing)
        .width(text_size::BODY)
        .center()
        .style(styling::row_tone(Tone::Accent, picked));
    let name = text(row.name.as_str())
        .wrapping(Wrapping::None)
        .style(styling::row_tone(row.tone(), picked));
    let mut line = row![mark, Container::new(name).width(Length::Fill).clip(true)]
        .spacing(gap::S)
        .align_y(Alignment::Center);
    if let Some((note, tone)) = row.note() {
        line = line.push(
            text(note)
                .wrapping(Wrapping::None)
                .style(styling::row_tone(tone, picked)),
        );
    }
    let video = row_button(line)
        .clip(true)
        .padding(gap::XS)
        .width(Length::Fill)
        .style(styling::list_row(picked));
    let video = Container::new(video);
    match (reached, row.playing) {
        (true, _) => video.id(Id::new(LIST.reached)).into(),
        (false, true) => video.id(Id::new(PLAYING.reached)).into(),
        (false, false) => video.into(),
    }
}

pub struct PlaylistWidget<'a> {
    base: Element<'a, Message>,
    state: &'a PlaylistWidgetState,
}

impl<'a> PlaylistWidget<'a> {
    pub fn new(state: &'a PlaylistWidgetState) -> Self {
        let rows = state.rows.iter().enumerate();
        let reached = state.selection.reach();
        let rows = rows.map(|(index, row)| {
            video(row, state.selection.contains(index), reached == Some(index))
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
        // A place among the dragged videos, or right above or below them,
        // is where they are already.
        if let FileInteraction::Pressing(_) = self.state.interaction
            && let Some(picked) = self.state.picked_rows()
            && (*picked.start()..=picked.end().saturating_add(1)).contains(&closest.1.index)
        {
            return None;
        }
        Some(closest.1)
    }

    fn file_at_position(
        &self,
        layout: iced::advanced::Layout<'_>,
        cursor_position: Point,
    ) -> Option<Video> {
        let files = self.state.playlist.iter().zip(layout.children());
        for (file, lay) in files {
            if lay.bounds().contains(cursor_position) {
                return Some(file.clone());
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
        if let Some(video) = self.file_at_position(layout, cursor_position) {
            shell.publish(Press { video }.into());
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
                shell.publish(Interaction(FileInteraction::None).into());
            }
            FileInteraction::Pressing(_) => {
                if dragged
                    && let Some(Index { index: to, .. }) =
                        self.closest_index(layout, state.cursor_position)
                {
                    shell.publish(Dragged { to }.into())
                }
                shell.publish(Release { dragged }.into())
            }
            FileInteraction::Released(_) => {
                shell.publish(Interaction(FileInteraction::None).into());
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
        let inner_state = state.state.downcast_ref::<InnerState>();
        // The ground of a row under the pointer that is not picked.
        if let Some(index) = inner_state.pointed
            && !self.state.selection.contains(index)
            && !self.drag_active(inner_state)
            && let Some(row) = layout.children().nth(index)
        {
            iced::advanced::Renderer::fill_quad(
                renderer,
                iced::advanced::renderer::Quad {
                    bounds: row.bounds(),
                    border: border::rounded(styling::RADIUS),
                    ..Default::default()
                },
                styling::pointed_ground(theme),
            );
        }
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
        let pointed = cursor
            .position()
            .and_then(|at| layout.children().position(|row| row.bounds().contains(at)));
        if pointed != inner_state.pointed {
            inner_state.pointed = pointed;
            shell.request_redraw();
        }

        // the keys of the playlist are in the table of shortcuts: here is
        // what the pointer does to it
        match &event {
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
                        && let Some(video) = self.file_at_position(layout, cursor_position)
                    {
                        shell.publish(OpenContext { video }.into());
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
                    shell.publish(Interaction(FileInteraction::PressingExternal).into())
                }
                iced::window::Event::FileDropped(file) => {
                    trace!(?file, "file dropped");
                    self.released(Some(file.clone()), false, inner_state, layout, shell)
                }
                iced::window::Event::FilesHoveredLeft => {
                    shell.publish(Interaction(FileInteraction::None).into())
                }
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
    /// The row under the pointer. Its button cannot tell, as this widget
    /// answers the pointer in its place: the widget draws its ground.
    pointed: Option<usize>,
}

#[derive(Debug, Default, Clone)]
pub struct PlaylistWidgetState {
    /// The videos of the playlist, as core has them.
    playlist: Playlist,
    /// The playlist as core describes it, a row for a video of `playlist`.
    rows: Vec<PlaylistRow>,
    /// The picked videos: the one last pressed is under the cursor, and
    /// with Shift held the videos from it to another were taken in.
    selection: Selection,
    /// The row that was pressed among several picked videos. They stay
    /// picked while the press lasts, so that they can be dragged together;
    /// let go of without a drag, the row is picked alone.
    held: Option<usize>,
    interaction: FileInteraction,
    /// Whether the menu of the picked videos is open.
    menu: bool,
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
    /// Shows the playlist as core has it and describes it. Picked videos
    /// stay picked wherever they are now.
    pub fn show(&mut self, playlist: Playlist, rows: Vec<PlaylistRow>) {
        if playlist != self.playlist {
            self.selection = self.selection_in(&playlist);
            self.held = None;
        }
        if self.selection.cursor().is_none() {
            self.menu = false;
            if !self.interaction.is_press_extern() {
                self.interaction = FileInteraction::None;
            }
        }
        self.playlist = playlist;
        self.rows = rows;
    }

    /// The picked videos as a selection of `playlist`, which takes the
    /// place of the one shown. A selection is rows that lie together, and
    /// it stays the videos the user picked: where those no longer lie
    /// together, or some are gone, only the video under the cursor stays
    /// picked, and none when that one is gone.
    fn selection_in(&self, playlist: &Playlist) -> Selection {
        let now_at = |row: usize| playlist.find(self.playlist.get(row)?);
        let Some(cursor) = self.selection.cursor().and_then(now_at) else {
            return Selection::default();
        };
        let alone = Selection::at(cursor);
        let picked = self.picked_rows().into_iter().flatten();
        let mut rows: Vec<Option<usize>> = picked.map(now_at).collect();
        rows.sort_unstable();
        let (Some(&Some(first)), Some(&Some(last))) = (rows.first(), rows.last()) else {
            // a video is gone: `None` sorts first
            return alone;
        };
        let together = last - first + 1 == rows.len();
        // the cursor is at one end of a selection, which reaches to the other
        let reach = match cursor {
            _ if !together => return alone,
            cursor if cursor == first => last,
            cursor if cursor == last => first,
            _ => return alone,
        };
        let mut selection = alone;
        selection.extend_to(reach);
        selection
    }

    pub fn rows(&self) -> &[PlaylistRow] {
        &self.rows
    }

    /// The pointer was pressed on `video`. That picks it alone; with
    /// `extend` it picks the videos from the one under the cursor to it.
    /// A press among several picked videos leaves them picked until it is
    /// let go of, because it may start a drag of them all.
    ///
    /// Says whether this is the second press on the one picked video soon
    /// after the first: that plays it.
    pub fn press(&mut self, video: &Video, extend: bool) -> bool {
        let Some(row) = self.playlist.find(video) else {
            return false;
        };
        let soon = matches!(
            self.interaction,
            FileInteraction::Released(when) if when.elapsed() < MAX_DOUBLE_CLICK_INTERVAL
        );
        let again = soon && !extend && self.selection == Selection::at(row);
        self.held = None;
        if extend {
            self.selection.extend_to(row);
        } else if self.selection.contains(row) {
            self.held = Some(row);
        } else {
            self.selection = Selection::at(row);
        }
        self.interaction = FileInteraction::Pressing(Instant::now());
        again
    }

    /// The press was let go of. If it was no drag, it was a click: on one
    /// of several picked videos it picks that one alone, and a second one
    /// soon after plays the video. A drag is neither.
    pub fn release(&mut self, dragged: bool) {
        let held = self.held.take();
        if dragged {
            self.interaction = FileInteraction::None;
            return;
        }
        if let Some(row) = held {
            self.selection = Selection::at(row);
        }
        self.interaction = FileInteraction::Released(Instant::now());
    }

    pub fn interaction(&mut self, interaction: FileInteraction) {
        self.interaction = interaction;
    }

    /// Takes the video below the picked ones in as well.
    pub fn extend(&mut self) {
        self.selection.extend(self.playlist.len());
        self.moved_by_key();
    }

    /// Moves the cursor up by one, and from the first video to the last.
    pub fn up(&mut self) {
        self.selection.up(self.playlist.len());
        self.moved_by_key();
    }

    /// Moves the cursor down by one, and from the last video to the first.
    pub fn down(&mut self) {
        self.selection.down(self.playlist.len());
        self.moved_by_key();
    }

    /// Whether a video of the playlist plays: there is one to go to.
    pub fn plays(&self) -> bool {
        self.rows.iter().any(|row| row.playing)
    }

    /// What to scroll to for the playing video to show: its row, found as
    /// the cursor's where the cursor is on it.
    pub fn playing_list(&self) -> List {
        let playing = self.rows.iter().position(|row| row.playing);
        match playing.is_some() && playing == self.selection.reach() {
            true => LIST,
            false => PLAYING,
        }
    }

    /// Puts the cursor on the playing video, if one of the playlist plays.
    pub fn go_to_playing(&mut self) {
        if let Some(row) = self.rows.iter().position(|row| row.playing) {
            self.go_to_row(row);
        }
    }

    /// Puts the cursor on `video`, if the playlist has it.
    pub fn go_to(&mut self, video: &Video) {
        if let Some(row) = self.playlist.find(video) {
            self.go_to_row(row);
        }
    }

    fn go_to_row(&mut self, row: usize) {
        self.selection = Selection::at(row);
        self.moved_by_key();
    }

    /// The cursor was moved without the pointer. A click that follows is
    /// the first on its video, wherever the click before it was.
    fn moved_by_key(&mut self) {
        self.held = None;
        if let FileInteraction::Released(_) = self.interaction {
            self.interaction = FileInteraction::None;
        }
    }

    /// Where the video under the cursor is in the playlist: the one an
    /// added video lands below.
    pub fn picked(&self) -> Option<usize> {
        self.picked_rows().and(self.selection.cursor())
    }

    /// The video under the cursor.
    pub fn picked_video(&self) -> Option<Video> {
        self.playlist.get(self.picked()?).cloned()
    }

    /// The picked video, if it is one and not several.
    fn only_picked(&self) -> Option<&Video> {
        let rows = self.picked_rows()?;
        match rows.start() == rows.end() {
            true => self.playlist.get(*rows.start()),
            false => None,
        }
    }

    /// The picked video, if it is one and not several.
    pub fn only_picked_video(&self) -> Option<Video> {
        self.only_picked().cloned()
    }

    /// Where the picked videos are in the playlist.
    fn picked_rows(&self) -> Option<RangeInclusive<usize>> {
        self.selection.rows(self.playlist.len())
    }

    /// The picked videos, in the order of the playlist.
    pub fn picked_videos(&self) -> Vec<Video> {
        let Some(rows) = self.picked_rows() else {
            return Vec::new();
        };
        let videos = self.playlist.iter().skip(*rows.start());
        videos.take(rows.count()).cloned().collect()
    }

    /// Opens the menu of the picked videos for a right click on `video`:
    /// if that is none of them, it is picked alone first.
    pub fn open_menu(&mut self, video: &Video) {
        let Some(row) = self.playlist.find(video) else {
            return;
        };
        if !self.selection.contains(row) {
            self.selection = Selection::at(row);
        }
        self.menu = true;
    }

    pub fn menu_open(&self) -> bool {
        self.menu
    }

    pub fn close_menu(&mut self) {
        self.menu = false;
    }
}

impl<'a> From<PlaylistWidget<'a>> for Element<'a, Message> {
    fn from(table: PlaylistWidget<'a>) -> Self {
        Element::new(table)
    }
}

/// A place between two videos, where a dragged one can be dropped.
#[derive(Default)]
struct Index {
    /// The video the place is in front of, as the playlist counts them
    /// now; its length for the place behind the last.
    index: usize,
    position: Point,
}
