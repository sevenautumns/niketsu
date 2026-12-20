//! How big an overlay is, and where on the screen it lies.
//!
//! One rule for all of them. A side of an overlay is as long as its content
//! where that is known (a form, the help, the menu, a name), and a share of
//! the screen within bounds where it is not (a list that is searched). No
//! overlay is larger than the screen, and none covers the footer, which
//! says the keys of the overlay.
//!
//! Every number an overlay is sized by is a constant of this file.

use ratatui::layout::{Margin, Position, Rect, Size};
use ratatui::text;

/// The rows the name of the program takes at the top of the screen.
pub(crate) const NAME_ROWS: u16 = 1;

/// The rows the footer takes at the bottom of the screen.
pub(crate) const FOOTER: u16 = 1;

/// The rows, or the columns, the border of a frame takes.
pub(crate) const BORDERS: u16 = 2;

/// The free columns at each side of a form and of a text, and the free
/// rows above and below them.
const PAD: u16 = 1;

/// The free rows between two fields of a form.
const FIELD_GAP: u16 = 1;

/// A side of an overlay: a share of the same side of the screen, in
/// percent, and the cells it is at least and at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    share: u16,
    min: u16,
    max: u16,
}

impl Span {
    /// The width of a form, of a short list and of the help.
    pub(crate) const NARROW: Span = Span::new(50, 60, 90);
    /// The width of an overlay in which something is searched.
    pub(crate) const WIDE: Span = Span::new(80, 76, 160);
    /// The height of a list that is short as a rule.
    pub(crate) const SHORT: Span = Span::new(50, 14, 24);
    /// The height of an overlay in which something is searched.
    pub(crate) const TALL: Span = Span::new(80, 20, 48);

    const fn new(share: u16, min: u16, max: u16) -> Self {
        Self { share, min, max }
    }

    /// The same span, of `min` cells at least: the content needs them.
    pub(crate) const fn at_least(self, min: u16) -> Self {
        let min = if min > self.min { min } else { self.min };
        Self { min, ..self }
    }

    /// The cells of the span on a screen of `screen` cells. The least
    /// outranks the most, and the screen both.
    pub(crate) fn of(self, screen: u16) -> u16 {
        let share = u32::from(screen) * u32::from(self.share) / 100;
        let share = u16::try_from(share).unwrap_or(u16::MAX);
        share.min(self.max).max(self.min).min(screen)
    }
}

/// Where on the screen an overlay lies.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchor {
    #[default]
    Middle,
    LowerRight,
    LowerLeft,
}

/// What of `screen` an overlay may cover: all but the footer.
pub(crate) fn room(screen: Rect) -> Rect {
    Rect {
        height: screen.height.saturating_sub(FOOTER),
        ..screen
    }
}

/// The area of an overlay that asks for `size`, on `screen`.
pub(crate) fn place(size: Size, anchor: Anchor, screen: Rect) -> Rect {
    let room = room(screen);
    let width = size.width.min(room.width);
    let height = size.height.min(room.height);
    let (left, above) = match anchor {
        Anchor::Middle => ((room.width - width) / 2, (room.height - height) / 2),
        Anchor::LowerRight => (room.width - width, room.height - height),
        Anchor::LowerLeft => (0, room.height - height),
    };
    Rect::new(room.x + left, room.y + above, width, height)
}

/// The rows under the field of the library folders that the folders a
/// typed path may go on to take at most, of `rows`: half of them. The
/// library folders keep the rest.
pub(crate) fn fitting(rows: u16) -> u16 {
    rows / 2
}

/// How many cells `text` is wide. A character may take two, or none.
pub(crate) fn width(text: &str) -> u16 {
    u16::try_from(text::Span::raw(text).width()).unwrap_or(u16::MAX)
}

/// The size of a form of `fields` fields where `room` is free: a row for
/// each field, a free row between two, and free cells around them all.
pub(crate) fn form(room: Size, fields: u16) -> Size {
    let (pad, gap) = form_free(room.height.saturating_sub(BORDERS), fields);
    let gaps = fields.saturating_sub(1) * gap;
    Size::new(
        Span::NARROW.of(room.width),
        fields + gaps + 2 * pad + BORDERS,
    )
}

/// The rows of the fields of a form, inside its border.
pub(crate) fn form_rows(inner: Rect, fields: u16) -> Vec<Rect> {
    let (pad, gap) = form_free(inner.height, fields);
    let fields_area = inner.inner(Margin::new(PAD, pad));
    (0..fields)
        .map(|field| {
            let row = Rect {
                y: fields_area.y.saturating_add(field * (1 + gap)),
                height: 1,
                ..fields_area
            };
            row.intersection(fields_area)
        })
        .collect()
}

/// The field of a form of `fields` fields, drawn in `area`, that `at` is on.
pub(crate) fn form_field_at(area: Rect, fields: u16, at: Position) -> Option<usize> {
    let inner = area.inner(Margin::new(BORDERS / 2, BORDERS / 2));
    let rows = form_rows(inner, fields);
    rows.iter().position(|row| row.contains(at))
}

/// The free rows of a form of `fields` fields that has `rows` rows inside
/// its border: those above and below the fields, and those between two.
///
/// On a screen too short for the form, the free rows go before a field
/// does: first those between the fields, then those above and below.
fn form_free(rows: u16, fields: u16) -> (u16, u16) {
    let gaps = fields.saturating_sub(1) * FIELD_GAP;
    if rows >= fields + gaps + 2 * PAD {
        (PAD, FIELD_GAP)
    } else if rows >= fields + 2 * PAD {
        (PAD, 0)
    } else {
        (0, 0)
    }
}

/// How wide an overlay is that shows a text of `cells` cells where `room`
/// is free: as wide as a form at least, as the text and what is around it
/// if that is more, and as an overlay in which something is searched at
/// most.
pub(crate) fn text_width(room: Size, cells: u16) -> u16 {
    cells
        .saturating_add(2 * PAD + BORDERS)
        .max(Span::NARROW.of(room.width))
        .min(Span::WIDE.of(room.width))
}

/// How many cells of a text a row holds in an overlay `width` cells wide.
pub(crate) fn text_cells(width: u16) -> u16 {
    width.saturating_sub(2 * PAD + BORDERS)
}

/// How tall an overlay is that shows `rows` rows of text.
pub(crate) fn text_height(rows: usize) -> u16 {
    u16::try_from(rows)
        .unwrap_or(u16::MAX)
        .saturating_add(2 * PAD + BORDERS)
}

/// Where the `rows` rows of a text are drawn, inside the border of their
/// overlay. On a screen too short for them, the free rows above and below
/// go first.
pub(crate) fn text_area(inner: Rect, rows: usize) -> Rect {
    let pad = match usize::from(inner.height) >= rows + usize::from(2 * PAD) {
        true => PAD,
        false => 0,
    };
    inner.inner(Margin::new(PAD, pad))
}

/// `text` in rows of at most `cells` cells. A row ends after a space where
/// one is in reach, and where it is full otherwise.
pub(crate) fn wrap(text: &str, cells: u16) -> Vec<String> {
    let cells = cells.max(1);
    let mut rows = vec![String::new()];
    let mut used = 0;
    for word in text.split_inclusive(' ') {
        // the space a word ends with may hang over the end of a row
        if used > 0 && used + width(word.trim_end()) > cells {
            rows.push(String::new());
            used = 0;
        }
        for char in word.chars() {
            let wide = width(char.encode_utf8(&mut [0; 4]));
            if used > 0 && used + wide > cells && char != ' ' {
                rows.push(String::new());
                used = 0;
            }
            rows.last_mut().expect("a first row").push(char);
            used += wide;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Rect = Rect::new(0, 0, 80, 24);
    const LARGE: Rect = Rect::new(0, 0, 250, 70);

    #[test]
    fn a_span_is_a_share_within_its_bounds() {
        let span = Span::new(50, 60, 90);
        assert_eq!(span.of(80), 60);
        assert_eq!(span.of(150), 75);
        assert_eq!(span.of(250), 90);
    }

    #[test]
    fn a_span_is_no_longer_than_the_screen() {
        assert_eq!(Span::new(50, 60, 90).of(40), 40);
        assert_eq!(Span::new(50, 60, 90).at_least(120).of(100), 100);
        assert_eq!(Span::new(80, 20, 48).of(0), 0);
        assert_eq!(Span::new(80, 20, 48).of(u16::MAX), 48);
    }

    #[test]
    fn what_the_content_needs_outranks_the_most() {
        assert_eq!(Span::new(50, 60, 90).at_least(100).of(150), 100);
        assert_eq!(Span::new(50, 60, 90).at_least(10).of(150), 75);
    }

    #[test]
    fn an_overlay_lies_in_the_middle_above_the_footer() {
        let area = place(Size::new(60, 9), Anchor::Middle, SMALL);
        assert_eq!(area, Rect::new(10, 7, 60, 9));
        assert!(area.bottom() <= SMALL.bottom() - FOOTER);
    }

    #[test]
    fn the_menu_lies_at_the_lower_right_above_the_footer() {
        let area = place(Size::new(34, 16), Anchor::LowerRight, SMALL);
        assert_eq!(area, Rect::new(46, 7, 34, 16));
    }

    #[test]
    fn an_overlay_larger_than_the_screen_is_the_screen_above_the_footer() {
        for anchor in [Anchor::Middle, Anchor::LowerRight, Anchor::LowerLeft] {
            let area = place(Size::new(300, 100), anchor, SMALL);
            assert_eq!(area, Rect::new(0, 0, 80, 23));
        }
        let none = Rect::new(0, 0, 80, 0);
        assert!(place(Size::new(60, 9), Anchor::Middle, none).is_empty());
    }

    #[test]
    fn an_overlay_lies_on_a_screen_that_does_not_start_at_the_origin() {
        let screen = Rect::new(5, 3, 80, 24);
        let area = place(Size::new(60, 9), Anchor::Middle, screen);
        assert_eq!(area, Rect::new(15, 10, 60, 9));
    }

    #[test]
    fn a_form_is_as_tall_as_its_fields_and_the_free_rows() {
        // three fields, two rows between them, one above and one below
        assert_eq!(form(room(SMALL).as_size(), 3), Size::new(60, 9));
        assert_eq!(form(room(LARGE).as_size(), 5), Size::new(90, 13));
        assert_eq!(form(room(SMALL).as_size(), 0).height, 2 * PAD + BORDERS);
    }

    #[test]
    fn a_form_asks_for_no_more_rows_than_it_fills() {
        let tall = |rows: u16, fields: u16| form(Size::new(80, rows), fields).height;
        assert_eq!(tall(13, 5), 13);
        // without the rows between the fields
        assert_eq!(tall(12, 5), 9);
        assert_eq!(tall(9, 5), 9);
        // and without those above and below
        assert_eq!(tall(8, 5), 7);
        assert_eq!(tall(3, 5), 7);

        // whatever it asks for, its fields are in the middle of it
        for rows in 7..20 {
            let asked = form(Size::new(80, rows), 5);
            let inner = Rect::new(1, 1, asked.width - BORDERS, asked.height - BORDERS);
            let fields = form_rows(inner, 5);
            let above = fields[0].y - inner.y;
            let below = inner.bottom() - fields[4].bottom();
            assert_eq!(above, below, "{rows} rows");
        }
    }

    fn rows_of(inner: Rect, fields: u16) -> Vec<u16> {
        form_rows(inner, fields).iter().map(|row| row.y).collect()
    }

    #[test]
    fn the_fields_of_a_form_are_a_row_apart() {
        let inner = Rect::new(1, 1, 58, 7);
        assert_eq!(rows_of(inner, 3), [2, 4, 6]);
        let row = form_rows(inner, 3)[0];
        assert_eq!((row.x, row.width, row.height), (2, 56, 1));
    }

    #[test]
    fn a_short_form_gives_up_its_free_rows_before_a_field() {
        // no room for the rows between the fields
        assert_eq!(rows_of(Rect::new(1, 1, 58, 6), 3), [2, 3, 4]);
        assert_eq!(rows_of(Rect::new(1, 1, 58, 5), 3), [2, 3, 4]);
        // nor for those above and below
        assert_eq!(rows_of(Rect::new(1, 1, 58, 4), 3), [1, 2, 3]);
        assert_eq!(rows_of(Rect::new(1, 1, 58, 3), 3), [1, 2, 3]);
    }

    #[test]
    fn a_field_that_does_not_fit_is_not_drawn() {
        let rows = form_rows(Rect::new(1, 1, 58, 2), 3);
        assert_eq!(rows[1].height, 1);
        assert!(rows[2].is_empty());
    }

    #[test]
    fn a_text_is_wrapped_after_a_space() {
        assert_eq!(
            wrap("Harbour Lights - 01.mkv", 10),
            ["Harbour ", "Lights - ", "01.mkv"]
        );
        assert_eq!(wrap("Harbour Lights", 14), ["Harbour Lights"]);
        assert_eq!(wrap("", 14), [""]);
    }

    #[test]
    fn a_word_longer_than_a_row_is_broken_where_the_row_is_full() {
        assert_eq!(
            wrap("Harbour_Lights_01.mkv", 8),
            ["Harbour_", "Lights_0", "1.mkv"]
        );
        assert_eq!(wrap("a Harbour_Lights", 8), ["a ", "Harbour_", "Lights"]);
        // nothing is lost where not even a character fits
        assert_eq!(wrap("ab", 0), ["a", "b"]);
    }

    #[test]
    fn a_wide_character_takes_two_cells() {
        assert_eq!(width("狼と香辛料"), 10);
        assert_eq!(wrap("狼と香辛料", 4), ["狼と", "香辛", "料"]);
        assert_eq!(wrap("狼と香辛料", 5), ["狼と", "香辛", "料"]);
    }

    #[test]
    fn a_text_overlay_is_as_wide_as_a_long_text_needs() {
        let room = room(Rect::new(0, 0, 150, 42)).as_size();
        // a short one is as wide as a form
        assert_eq!(text_width(room, 6), Span::NARROW.of(room.width));
        // a longer one as wide as it is and what is around it
        assert_eq!(text_width(room, 100), 104);
        assert_eq!(text_cells(104), 100);
        // and the longest is wrapped into the widest overlay there is
        assert_eq!(text_width(room, 300), Span::WIDE.of(room.width));
        assert_eq!(text_width(room, u16::MAX), 120);
    }

    #[test]
    fn a_text_gives_up_its_free_rows_on_a_short_screen() {
        let inner = Rect::new(1, 1, 58, 3);
        assert_eq!(text_height(1), 5);
        assert_eq!(text_area(inner, 1), Rect::new(2, 2, 56, 1));
        assert_eq!(text_area(inner, 2), Rect::new(2, 1, 56, 3));
    }
}
