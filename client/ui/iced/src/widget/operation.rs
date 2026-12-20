//! What a key that moves in a list needs to know of the widgets as they are
//! laid out, asked by an [`Operation`].
//!
//! A click is on a row the user sees. A key is not: it moves the cursor to
//! the next row, takes one into the selection or jumps to a video, and the
//! row it reaches may lie outside of what the list shows. [`reveal`] scrolls
//! the list just far enough to show that row in full, and not at all when
//! it shows already. [`centre`] puts a row that was jumped to in the middle.
//!
//! And a key may not be meant for the list: [`typing`] says whether a
//! field has the keyboard.

use std::ops::Range;

use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, scroll_to};
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation, operate};
use iced::{Rectangle, Task, Vector};

/// A list the keys move in, by the ids of two of its widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct List {
    /// What the list scrolls in.
    pub scroll: &'static str,
    /// The container of the row its selection reaches to
    /// ([`Selection::reach`](niketsu_core::ui::Selection::reach)).
    pub reached: &'static str,
}

/// Scrolls `list` so that the row its selection reaches to shows.
pub fn reveal<T: Send + 'static>(list: List) -> Task<T> {
    operate(Reveal::new(list, offset_showing))
}

/// Scrolls `list` so that the row its selection reaches to is in the
/// middle, as far as the list goes.
pub fn centre<T: Send + 'static>(list: List) -> Task<T> {
    operate(Reveal::new(list, offset_centring))
}

/// Whether a field has the keyboard: what is typed goes to it.
pub fn typing() -> Task<bool> {
    operate(Typing(false))
}

/// Looks for a widget that has the focus. Of the widgets of the window
/// only its fields take it.
struct Typing(bool);

impl Operation<bool> for Typing {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }

    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.0)
    }
}

/// How far a list has to be scrolled to show `row` in full, and `None` if
/// it shows already. `row` is from where the row begins to where it ends,
/// counted from the start of everything the list holds; the list shows
/// `height` of that, from `scrolled` on.
///
/// The row comes to lie at the edge it was beyond: a row above at the top,
/// a row below at the bottom. Of a row that is taller than the list, its
/// start shows.
fn offset_showing(row: Range<f32>, scrolled: f32, height: f32) -> Option<f32> {
    if row.start < scrolled {
        Some(row.start)
    } else if row.end > scrolled + height {
        Some((row.end - height).min(row.start))
    } else {
        None
    }
}

/// How far a list has to be scrolled for `row` to lie in its middle,
/// counted as in [`offset_showing`]. What is beyond the end of the list, the
/// list itself does not scroll to.
fn offset_centring(row: Range<f32>, _scrolled: f32, height: f32) -> Option<f32> {
    Some(((row.start + row.end - height) / 2.0).max(0.0))
}

/// Looks the list and its row up in the widgets as they are laid out. What
/// it finds says how far to scroll, which is done by the operation that
/// follows it: the row lies inside of what scrolls, and is found after it.
struct Reveal {
    /// Says how far to scroll, from where the row is, how far the list is
    /// scrolled and how much of it shows.
    offset: fn(Range<f32>, f32, f32) -> Option<f32>,
    scroll: Id,
    reached: Id,
    /// Where what scrolls is, where all it holds would be, and how far it
    /// is scrolled.
    scrolling: Option<(Rectangle, Rectangle, Vector)>,
    /// Where the row is, among all the list holds.
    row: Option<Rectangle>,
}

impl Reveal {
    fn new(list: List, offset: fn(Range<f32>, f32, f32) -> Option<f32>) -> Self {
        Self {
            offset,
            scroll: Id::new(list.scroll),
            reached: Id::new(list.reached),
            scrolling: None,
            row: None,
        }
    }

    /// How far the list is to be scrolled, if at all.
    fn offset(&self) -> Option<f32> {
        let (shown, held, scrolled) = self.scrolling?;
        let row = self.row?;
        let start = row.y - held.y;
        (self.offset)(start..start + row.height, scrolled.y, shown.height)
    }
}

impl<T: 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.scrolling = Some((bounds, content_bounds, translation));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.reached) {
            self.row = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<T> {
        match self.offset() {
            Some(y) => {
                let offset = AbsoluteOffset {
                    x: None,
                    y: Some(y),
                };
                Outcome::Chain(Box::new(scroll_to(self.scroll.clone(), offset)))
            }
            None => Outcome::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list that shows 100 of what it holds.
    const HEIGHT: f32 = 100.0;

    #[test]
    fn a_row_that_shows_is_not_scrolled_to() {
        assert_eq!(offset_showing(0.0..20.0, 0.0, HEIGHT), None);
        assert_eq!(offset_showing(80.0..100.0, 0.0, HEIGHT), None);
        assert_eq!(offset_showing(50.0..70.0, 50.0, HEIGHT), None);
        assert_eq!(offset_showing(130.0..150.0, 50.0, HEIGHT), None);
    }

    #[test]
    fn a_row_below_comes_to_lie_at_the_bottom() {
        assert_eq!(offset_showing(90.0..110.0, 0.0, HEIGHT), Some(10.0));
        assert_eq!(offset_showing(480.0..500.0, 50.0, HEIGHT), Some(400.0));
    }

    #[test]
    fn a_row_above_comes_to_lie_at_the_top() {
        assert_eq!(offset_showing(40.0..60.0, 50.0, HEIGHT), Some(40.0));
        assert_eq!(offset_showing(0.0..20.0, 400.0, HEIGHT), Some(0.0));
    }

    #[test]
    fn of_a_row_taller_than_the_list_the_start_shows() {
        assert_eq!(offset_showing(200.0..350.0, 0.0, HEIGHT), Some(200.0));
    }
}
