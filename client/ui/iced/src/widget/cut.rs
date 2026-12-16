//! A name in one line, cut where it is too long for its row: then it ends
//! in core's [`CUT_NAME_END`], `gap::XS` after the start of the name that
//! fits and `gap::XS` short of the row's end, as the TUI's ends in a space
//! and a free cell. iced 0.14 cannot end a clipped text in an ellipsis, so
//! the name is measured here. What a search matched is underlined.
//!
//! A name is laid out once, whole; where it is cut is read from where its
//! letters were laid, so that a new width lays out nothing again and the
//! same width does nothing: a playlist may hold a thousand rows.

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Quad;
use iced::advanced::text::{Paragraph as _, Renderer as _, Shaping, Span, Text, Wrapping};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Renderer as _, mouse, renderer, text};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, alignment};
use itertools::Itertools;
use niketsu_core::ui::{CUT_NAME_END, Tone};

use crate::styling::{self, space as gap};

/// How thick an underline is, as iced's rich text draws it.
const UNDERLINE: f32 = 1.0;
/// How far above the foot of its line an underline lies, in parts of the
/// size of the text, as iced's rich text draws it.
const UNDERLINE_RISE: f32 = 0.08;
/// The middle of something is half of it.
const HALF: f32 = 0.5;

/// `name` in the colour of `tone`, as wide as its row, cut where it is too
/// long for it.
pub struct Cut<'a> {
    name: &'a str,
    /// The characters of the name to underline, by their place.
    hits: &'a [usize],
    tone: Tone,
    /// Whether the name is on a row of a list that may be picked or
    /// pointed at, and picked: its tone then reads on that row's ground.
    row: Option<bool>,
}

pub fn cut(name: &str, tone: Tone) -> Cut<'_> {
    Cut {
        name,
        hits: &[],
        tone,
        row: None,
    }
}

impl<'a> Cut<'a> {
    /// Underlines the characters of the name at `hits`: what a search
    /// matched.
    pub fn underline(self, hits: &'a [usize]) -> Self {
        Self { hits, ..self }
    }

    /// Takes the tone that reads on a row of a list, `picked` or not.
    pub fn on_row(self, picked: bool) -> Self {
        Self {
            row: Some(picked),
            ..self
        }
    }
}

/// A name laid out whole, once for it and what of it is underlined.
struct LaidOut {
    name: String,
    hits: Vec<usize>,
    whole: Paragraph,
    end: Paragraph,
    /// Where the underlined characters lie, from the start of the name.
    underlined: Vec<Rectangle>,
}

#[derive(Default)]
struct State {
    laid_out: Option<LaidOut>,
    /// The width the name was cut for, and where its start ends: nowhere
    /// for a name that fits, or one of which not even a letter does.
    cut: Option<(f32, Option<f32>)>,
    /// What is read: the name, or its start and the ending.
    read: String,
}

/// `spans` in one line, as the window writes its text.
fn paragraph(spans: &[Span<'_>], renderer: &Renderer) -> Paragraph {
    Paragraph::with_spans(Text {
        content: spans,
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

impl LaidOut {
    fn new(name: &str, hits: &[usize], renderer: &Renderer) -> Self {
        let parts = name
            .chars()
            .enumerate()
            .chunk_by(|(at, _)| hits.contains(at));
        let spans: Vec<(Span<'_>, bool)> = parts
            .into_iter()
            .map(|(hit, part)| (Span::new(String::from_iter(part.map(|(_, c)| c))), hit))
            .collect();
        let underlined = spans.iter().positions(|(_, hit)| *hit);
        let spans: Vec<Span<'_>> = spans.iter().map(|(span, _)| span.clone()).collect();
        let whole = paragraph(&spans, renderer);
        let underlined = underlined.flat_map(|at| whole.span_bounds(at)).collect();
        Self {
            name: name.to_string(),
            hits: hits.to_vec(),
            end: paragraph(&[Span::new(CUT_NAME_END)], renderer),
            whole,
            underlined,
        }
    }

    /// Where the longest start of the name ends that ends within `room`
    /// and not in a space: its length and how wide it is. A glyph that is
    /// part of a cluster ends the start only with the cluster.
    fn start_within(&self, room: f32) -> Option<(usize, f32)> {
        let line = self.whole.buffer().layout_runs().next()?;
        let mut glyphs = line.glyphs.iter().peekable();
        let mut start = None;
        while let Some(glyph) = glyphs.next() {
            let ends = glyph.x + glyph.w;
            if ends > room {
                break;
            }
            let cluster_ends = glyphs.peek().is_none_or(|next| next.start != glyph.start);
            let letter = self.name.get(glyph.start..glyph.end).map(str::trim);
            if cluster_ends && letter.is_some_and(|letter| !letter.is_empty()) {
                start = Some((glyph.end, ends));
            }
        }
        start
    }
}

impl State {
    /// Cuts the name laid out for a row `width` wide: where it does not
    /// fit, it ends where its start fits before the ending and its gaps.
    fn cut(&mut self, width: f32) {
        let Some(laid_out) = &self.laid_out else {
            return;
        };
        let room = width - laid_out.end.min_width() - 2.0 * gap::XS;
        let start = match laid_out.whole.min_width() <= width {
            true => None,
            false => laid_out.start_within(room),
        };
        self.read = match start {
            Some((length, _)) => format!("{}{CUT_NAME_END}", &laid_out.name[..length]),
            None => laid_out.name.clone(),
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
        let laid_out = state.laid_out.as_ref();
        if laid_out.is_none_or(|laid_out| laid_out.name != self.name || laid_out.hits != self.hits)
        {
            state.laid_out = Some(LaidOut::new(self.name, self.hits, renderer));
            state.cut = None;
        }
        let width = limits.max().width;
        if state.cut.is_none_or(|(cut_for, _)| cut_for != width) {
            state.cut(width);
        }
        let height = state
            .laid_out
            .as_ref()
            .map_or(0.0, |l| l.whole.min_height());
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
        let Some(laid_out) = &state.laid_out else {
            return;
        };
        let colour = match self.row {
            Some(picked) => styling::row_tone(self.tone, picked)(theme).color,
            None => styling::tone(self.tone)(theme).color,
        };
        let colour = colour.unwrap_or(defaults.text_color);
        let bounds = layout.bounds();
        let at = bounds.position();
        // the start of the name, before its ending if it is cut
        let start = match state.cut {
            Some((_, Some(start))) => Rectangle {
                width: start,
                ..bounds
            },
            _ => bounds,
        };
        let Some(shown) = start.intersection(viewport) else {
            return;
        };
        renderer.fill_paragraph(&laid_out.whole, at, colour, shown);
        let size = renderer.default_size().0;
        // the text's foot, in the middle of its line
        let height = laid_out.whole.min_height();
        let foot = size + (height - size) * HALF - size * UNDERLINE_RISE;
        for underlined in &laid_out.underlined {
            let line = Point::new(underlined.x, underlined.y + foot);
            let line = Rectangle::new(line, Size::new(underlined.width, UNDERLINE));
            if let Some(bounds) = (line + Vector::new(at.x, at.y)).intersection(&shown) {
                renderer.fill_quad(
                    Quad {
                        bounds,
                        ..Quad::default()
                    },
                    colour,
                );
            }
        }
        if let Some((_, Some(start))) = state.cut
            && let Some(shown) = bounds.intersection(viewport)
        {
            let after = Vector::new(start + gap::XS, 0.0);
            renderer.fill_paragraph(&laid_out.end, at + after, colour, shown);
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
