//! Which rows of a list a user acts on. Both front ends keep a
//! [`Selection`] for a list a user can select several rows of, so that
//! what a selection is, and what moving the cursor does to it, is decided
//! once.

use std::ops::RangeInclusive;

/// The rows of a list a user acts on: the row under the cursor, and the
/// rows next to it that were taken into the selection as well.
///
/// The rows of a selection lie together. Rows count from 0, and a function
/// that needs to know where the list ends takes its length, `len`: the
/// selection keeps no list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    /// The row under the cursor, and the row the selection reaches to:
    /// above the cursor, below it, or the same row for a selection of one.
    ends: Option<(usize, usize)>,
}

impl Selection {
    /// The selection of the one row `row`, with the cursor on it.
    pub const fn at(row: usize) -> Self {
        Self {
            ends: Some((row, row)),
        }
    }

    /// The row under the cursor, if the list has a cursor.
    pub const fn cursor(&self) -> Option<usize> {
        match self.ends {
            Some((cursor, _)) => Some(cursor),
            None => None,
        }
    }

    /// The row the selection reaches to from the cursor: the row that was
    /// last taken in, and the cursor's own row in a selection of one. It
    /// is the row a key has just moved to, so a list that scrolls shows it.
    pub const fn reach(&self) -> Option<usize> {
        match self.ends {
            Some((_, reach)) => Some(reach),
            None => None,
        }
    }

    /// Puts the cursor on `row`, or takes it off the list. A cursor that
    /// moves leaves the selection: what is selected then is its row alone.
    pub fn move_to(&mut self, row: Option<usize>) {
        self.ends = row.map(|row| (row, row));
    }

    /// Moves the cursor up by one in a list of `len` rows, and from the
    /// first row to the last. A list without a cursor gets it on the first
    /// row.
    pub fn up(&mut self, len: usize) {
        let last = len.checked_sub(1);
        self.move_to(match self.cursor() {
            _ if len == 0 => None,
            Some(0) => last,
            Some(cursor) => Some(cursor - 1),
            None => Some(0),
        });
    }

    /// Moves the cursor down by one in a list of `len` rows, and from the
    /// last row to the first. A list without a cursor gets it on the first
    /// row.
    pub fn down(&mut self, len: usize) {
        self.move_to(match self.cursor() {
            _ if len == 0 => None,
            Some(cursor) if cursor.saturating_add(1) < len => Some(cursor + 1),
            Some(_) | None => Some(0),
        });
    }

    /// Takes the next row of a list of `len` rows into the selection: the
    /// row below its last. The cursor is on its first row afterwards.
    /// Nothing is taken in at the end of the list, or without a cursor.
    pub fn extend(&mut self, len: usize) {
        let Some((first, last)) = self.span() else {
            return;
        };
        let last = match last.saturating_add(1) < len {
            true => last + 1,
            false => last,
        };
        self.ends = Some((first, last));
    }

    /// Takes the row above the selection's first into it: the mirror of
    /// [`extend`](Self::extend). The cursor is on its last row afterwards.
    /// Nothing is taken in at the start of the list, or without a cursor.
    pub fn extend_up(&mut self) {
        self.ends = self
            .span()
            .map(|(first, last)| (last, first.saturating_sub(1)));
    }

    /// Makes the selection reach from the cursor to `row`, whichever of
    /// the two comes first. Without a cursor, `row` gets it.
    pub fn extend_to(&mut self, row: usize) {
        let cursor = self.cursor().unwrap_or(row);
        self.ends = Some((cursor, row));
    }

    /// The rows of the selection in a list of `len` rows, from the first to
    /// the last. What of the selection lies beyond the end of the list is
    /// not a row of it, and a cursor beyond the end selects nothing.
    pub fn rows(&self, len: usize) -> Option<RangeInclusive<usize>> {
        let (first, last) = self.span()?;
        let end = len.checked_sub(1)?;
        (self.cursor()? <= end).then(|| first.min(end)..=last.min(end))
    }

    /// Whether `row` is in the selection.
    pub fn contains(&self, row: usize) -> bool {
        self.span()
            .is_some_and(|(first, last)| (first..=last).contains(&row))
    }

    /// The first and the last row of the selection.
    fn span(&self) -> Option<(usize, usize)> {
        let (cursor, reach) = self.ends?;
        Some((cursor.min(reach), cursor.max(reach)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The selection that reaches from the cursor on `cursor` to `reach`.
    fn between(cursor: usize, reach: usize) -> Selection {
        let mut selection = Selection::at(cursor);
        selection.extend_to(reach);
        selection
    }

    #[test]
    fn a_list_starts_without_a_cursor_and_with_nothing_selected() {
        let selection = Selection::default();
        assert_eq!(selection.cursor(), None);
        assert_eq!(selection.rows(5), None);
        assert!(!selection.contains(0));
    }

    #[test]
    fn the_row_under_the_cursor_is_selected() {
        let selection = Selection::at(2);
        assert_eq!(selection.cursor(), Some(2));
        assert_eq!(selection.rows(5), Some(2..=2));
        assert!(selection.contains(2));
        assert!(!selection.contains(1) && !selection.contains(3));
    }

    #[test]
    fn the_next_row_is_taken_in_up_to_the_end_of_the_list() {
        let mut selection = Selection::at(2);
        selection.extend(5);
        assert_eq!(selection.rows(5), Some(2..=3));
        selection.extend(5);
        selection.extend(5);
        assert_eq!(selection.rows(5), Some(2..=4), "the list ends there");
        assert_eq!(selection.cursor(), Some(2));

        let mut nothing = Selection::default();
        nothing.extend(5);
        assert_eq!(nothing, Selection::default(), "no cursor, no selection");
    }

    #[test]
    fn a_selection_reaches_to_a_row_above_or_below_the_cursor() {
        let below = between(1, 3);
        assert_eq!(below.rows(5), Some(1..=3));
        assert_eq!(below.cursor(), Some(1));

        let above = between(3, 1);
        assert_eq!(above.rows(5), Some(1..=3));
        assert_eq!(above.cursor(), Some(3));
        assert!(above.contains(1) && above.contains(2) && above.contains(3));
        assert!(!above.contains(0) && !above.contains(4));

        // reaching again goes from the cursor, not from where it reached
        let mut again = above;
        again.extend_to(4);
        assert_eq!(again.rows(5), Some(3..=4));

        let mut first = Selection::default();
        first.extend_to(2);
        assert_eq!(first, Selection::at(2), "without a cursor the row gets it");
    }

    #[test]
    fn the_next_row_is_the_one_below_the_last_wherever_the_cursor_is() {
        let mut selection = between(3, 1);
        selection.extend(6);
        assert_eq!(selection.rows(6), Some(1..=4));
        assert_eq!(selection.cursor(), Some(1), "the cursor is on the first");
    }

    #[test]
    fn a_selection_grows_both_ways_from_whichever_end() {
        let ends = |selection: Selection| (selection.cursor(), selection.reach());
        let mut selection = Selection::at(2);
        selection.extend(5);
        selection.extend_up();
        assert_eq!(selection.rows(5), Some(1..=3));
        assert_eq!(ends(selection), (Some(3), Some(1)), "reaching up");
        selection.extend(5);
        assert_eq!(selection.rows(5), Some(1..=4));
        assert_eq!(ends(selection), (Some(1), Some(4)), "reaching down");

        selection.extend_up();
        selection.extend_up();
        assert_eq!(selection.rows(5), Some(0..=4), "the list starts there");

        let mut nothing = Selection::default();
        nothing.extend_up();
        assert_eq!(nothing, Selection::default(), "no cursor, no selection");
    }

    #[test]
    fn a_selection_reaches_to_the_row_a_key_moved_to() {
        assert_eq!(Selection::default().reach(), None);

        let mut selection = Selection::at(2);
        assert_eq!(selection.reach(), Some(2), "the row under the cursor");
        selection.down(5);
        assert_eq!(selection.reach(), Some(3));
        selection.up(5);
        assert_eq!(selection.reach(), Some(2));

        // the row taken in, while the cursor stays on the first
        selection.extend(5);
        assert_eq!(selection.reach(), Some(3));
        selection.extend(5);
        assert_eq!((selection.cursor(), selection.reach()), (Some(2), Some(4)));

        assert_eq!(between(3, 1).reach(), Some(1), "above the cursor too");
    }

    #[test]
    fn a_cursor_that_moves_leaves_the_selection() {
        let mut selection = between(1, 3);
        selection.move_to(Some(2));
        assert_eq!(selection, Selection::at(2));

        let mut selection = between(1, 3);
        selection.down(5);
        assert_eq!(selection, Selection::at(2));

        let mut selection = between(1, 3);
        selection.up(5);
        assert_eq!(selection, Selection::at(0));

        selection.move_to(None);
        assert_eq!(selection, Selection::default());
    }

    #[test]
    fn the_cursor_goes_round_the_list() {
        let mut selection = Selection::at(0);
        selection.up(3);
        assert_eq!(selection.cursor(), Some(2));
        selection.down(3);
        assert_eq!(selection.cursor(), Some(0));
        selection.down(3);
        assert_eq!(selection.cursor(), Some(1));

        // a list that got shorter than where the cursor is
        let mut beyond = Selection::at(7);
        beyond.down(3);
        assert_eq!(beyond.cursor(), Some(0));
    }

    #[test]
    fn a_list_without_a_cursor_gets_it_on_the_first_row() {
        for to in [Selection::up, Selection::down] {
            let mut selection = Selection::default();
            to(&mut selection, 3);
            assert_eq!(selection.cursor(), Some(0));
        }
    }

    #[test]
    fn an_empty_list_has_no_cursor() {
        for to in [Selection::up, Selection::down] {
            let mut selection = Selection::at(0);
            to(&mut selection, 0);
            assert_eq!(selection.cursor(), None);
        }
        assert_eq!(Selection::at(0).rows(0), None);
    }

    #[test]
    fn what_lies_beyond_the_end_of_the_list_is_no_row_of_the_selection() {
        // the list got shorter below the selection
        assert_eq!(between(1, 6).rows(4), Some(1..=3));
        assert_eq!(between(3, 1).rows(3), None, "the cursor is beyond it");
        assert_eq!(Selection::at(4).rows(4), None);
    }
}
