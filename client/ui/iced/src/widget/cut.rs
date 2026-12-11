//! A name in one line, cut where it is too long for its row: then it ends
//! in core's [`CUT_NAME_END`], `gap::XS` after the start of the name that
//! fits and `gap::XS` short of the row's end, as the TUI's ends in a space
//! and a free cell. iced 0.14 cannot end a clipped text in an ellipsis, so
//! the name is measured here.
//!
//! A name is laid out once, whole; where it is cut is read from where its
//! letters were laid, so that a new width lays out nothing again and the
//! same width does nothing: a playlist may hold a thousand rows.

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{Paragraph as _, Renderer as _, Shaping, Text, Wrapping};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{mouse, renderer, text};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme, Vector, alignment};
use niketsu_core::ui::{CUT_NAME_END, Tone};

use crate::styling::{self, space as gap};

/// `name` in the colour of `tone`, as wide as its row, cut where it is too
/// long for it.
pub struct Cut<'a> {
    name: &'a str,
    tone: Tone,
}

pub fn cut(name: &str, tone: Tone) -> Cut<'_> {
    Cut { name, tone }
}

#[derive(Default)]
struct State {
    /// The name laid out whole, and the ending, both once for each name.
    laid_out: Option<(String, Paragraph, Paragraph)>,
    /// The width the name was cut for, and where its start ends: nowhere
    /// for a name that fits, or one of which not even a letter does.
    cut: Option<(f32, Option<f32>)>,
    /// What is read: the name, or its start and the ending.
    read: String,
}

/// `content` in one line, as the window writes its text.
fn paragraph(content: &str, renderer: &Renderer) -> Paragraph {
    Paragraph::with_text(Text {
        content,
        bounds: Size::INFINITE,
        size: renderer.default_size(),
        line_height: text::LineHeight::default(),
        font: renderer.default_font(),
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: Shaping::default(),
        wrapping: Wrapping::None,
    })
}

/// Where the longest start of `name`, laid out as `whole`, ends that ends
/// within `room` and not in a space: its length and how wide it is. A
/// glyph that is part of a cluster ends the start only with the cluster.
fn start_within(name: &str, whole: &Paragraph, room: f32) -> Option<(usize, f32)> {
    let line = whole.buffer().layout_runs().next()?;
    let mut glyphs = line.glyphs.iter().peekable();
    let mut start = None;
    while let Some(glyph) = glyphs.next() {
        let ends = glyph.x + glyph.w;
        if ends > room {
            break;
        }
        let cluster_ends = glyphs.peek().is_none_or(|next| next.start != glyph.start);
        let letter = name.get(glyph.start..glyph.end).map(str::trim);
        if cluster_ends && letter.is_some_and(|letter| !letter.is_empty()) {
            start = Some((glyph.end, ends));
        }
    }
    start
}

impl State {
    /// Cuts the name laid out for a row `width` wide: where it does not
    /// fit, it ends where its start fits before the ending and its gaps.
    fn cut(&mut self, width: f32) {
        let Some((name, whole, end)) = &self.laid_out else {
            return;
        };
        let room = width - end.min_width() - 2.0 * gap::XS;
        let start = match whole.min_width() <= width {
            true => None,
            false => start_within(name, whole, room),
        };
        self.read = match start {
            Some((length, _)) => format!("{}{CUT_NAME_END}", &name[..length]),
            None => name.clone(),
        };
        self.cut = Some((width, start.map(|(_, ends)| ends)));
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Cut<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        if state
            .laid_out
            .as_ref()
            .is_none_or(|(name, ..)| name != self.name)
        {
            let whole = paragraph(self.name, renderer);
            let end = paragraph(CUT_NAME_END, renderer);
            state.laid_out = Some((self.name.to_string(), whole, end));
            state.cut = None;
        }
        let width = limits.max().width;
        if state.cut.is_none_or(|(cut_for, _)| cut_for != width) {
            state.cut(width);
        }
        let height = state
            .laid_out
            .as_ref()
            .map_or(0.0, |(_, whole, _)| whole.min_height());
        layout::Node::new(limits.resolve(Length::Fill, Length::Shrink, Size::new(width, height)))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let Some((_, whole, end)) = &state.laid_out else {
            return;
        };
        let colour = styling::tone(self.tone)(theme).color;
        let colour = colour.unwrap_or(defaults.text_color);
        let bounds = layout.bounds();
        let at = bounds.position();
        let Some((_, Some(start))) = state.cut else {
            if let Some(shown) = bounds.intersection(viewport) {
                renderer.fill_paragraph(whole, at, colour, shown);
            }
            return;
        };
        let start_bounds = Rectangle {
            width: start,
            ..bounds
        };
        if let Some(shown) = start_bounds.intersection(viewport) {
            renderer.fill_paragraph(whole, at, colour, shown);
        }
        if let Some(shown) = bounds.intersection(viewport) {
            let after = Vector::new(start + gap::XS, 0.0);
            renderer.fill_paragraph(end, at + after, colour, shown);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_ref::<State>();
        operation.text(None, layout.bounds(), &state.read);
    }
}

impl<'a, Message> From<Cut<'a>> for Element<'a, Message> {
    fn from(cut: Cut<'a>) -> Self {
        Element::new(cut)
    }
}
