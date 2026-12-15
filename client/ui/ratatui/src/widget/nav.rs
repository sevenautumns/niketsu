use std::iter;
use std::ops::RangeInclusive;

use niketsu_core::ui::Selection;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::widgets::{HighlightSpacing, List, ListState, ScrollbarState, StatefulWidget};

/// A list with a cursor, of which several rows can be selected.
///
/// Where the cursor is and which rows are selected is core's
/// [`Selection`], the one iced keeps for its lists too. What is the TUI's
/// own is how far the list is scrolled.
#[derive(Debug, Default, Clone)]
pub struct ListNavigationState {
    selection: Selection,
    /// How far the list is scrolled. Its cursor is the selection's, given
    /// to it when the list is drawn.
    list_state: ListState,
    /// Whether the cursor has jumped to its row since the list was drawn:
    /// the row is drawn in the middle then.
    jumped: bool,
    list_len: usize,
    vertical_scroll_state: ScrollbarState,
    drawn: Drawn,
}

/// Where the rows of a list were drawn last: what the pointer is on.
#[derive(Debug, Default, Clone)]
pub struct Drawn {
    area: Rect,
    /// The row on each line of `area`, from the top, as far as there are
    /// rows.
    lines: Vec<usize>,
}

impl Drawn {
    /// A list drawn in `area` from the row `offset` on, whose rows are as
    /// tall as `heights` says. A row that does not fit whole is not drawn.
    pub fn new(area: Rect, offset: usize, heights: impl IntoIterator<Item = usize>) -> Self {
        let mut free = usize::from(area.height);
        let rows = heights.into_iter().enumerate().skip(offset);
        let lines = rows.map_while(|(row, height)| {
            free = free.checked_sub(height)?;
            Some(iter::repeat_n(row, height))
        });
        let lines = lines.flatten().collect();
        Self { area, lines }
    }

    /// The row drawn at `at`.
    pub fn row_at(&self, at: Position) -> Option<usize> {
        let line = at.y.checked_sub(self.area.y)?;
        let row = self.lines.get(usize::from(line)).copied();
        row.filter(|_| self.area.contains(at))
    }

    /// The row past the last one drawn, or with `up` past the first, of a
    /// list of `rows` rows.
    pub fn beyond(&self, up: bool, rows: usize) -> Option<usize> {
        match up {
            true => self.lines.first()?.checked_sub(1),
            false => Some(self.lines.last()? + 1).filter(|row| *row < rows),
        }
    }
}

/// How far Page Up and Page Down move the cursor.
const PAGE: isize = 5;

/// A list the cursor moves in. The ways it moves follow from where it is
/// and how many rows there are.
pub trait Navigate {
    /// The row under the cursor.
    fn cursor(&self) -> Option<usize>;
    /// How many rows the list has.
    fn rows(&self) -> usize;
    /// Puts the cursor on `row`, and the scrollbar with it.
    fn go_to(&mut self, row: usize);
    /// Whether `row` is one that something would be done to.
    fn selects(&self, row: usize) -> bool {
        self.cursor() == Some(row)
    }
    /// Where its rows were drawn last.
    fn drawn(&self) -> &Drawn;

    /// Moves the cursor by `rows`, down or with a minus up, as far as the
    /// list goes. A list without a cursor gets it on the first row.
    fn go_by(&mut self, rows: isize) {
        let to = self.cursor().map_or(0, |at| at.saturating_add_signed(rows));
        self.go_to(to.min(self.rows().saturating_sub(1)));
    }

    fn up(&mut self) {
        self.go_by(-1);
    }

    fn down(&mut self) {
        self.go_by(1);
    }

    fn page_up(&mut self) {
        self.go_by(-PAGE);
    }

    fn page_down(&mut self) {
        self.go_by(PAGE);
    }

    fn first(&mut self) {
        self.go_to(0);
    }

    fn last(&mut self) {
        self.go_to(self.rows().saturating_sub(1));
    }

    /// Takes the row below the selection into it. A list that selects one
    /// row at most takes none in.
    fn extend_down(&mut self) {}
    /// Takes the row above the selection into it, as `extend_down` does
    /// the one below.
    fn extend_up(&mut self) {}
    /// Makes the selection reach from the cursor to `row`. A list that
    /// selects one row at most puts the cursor there.
    fn extend_to(&mut self, row: usize) {
        self.go_to(row);
    }
}

impl ListNavigationState {
    pub fn set_vertical_scroll_state(&mut self) {
        if let Some(i) = self.selection.reach() {
            self.vertical_scroll_state = self.vertical_scroll_state.position(i);
        }
    }

    pub fn vertical_scroll_state(&self) -> ScrollbarState {
        self.vertical_scroll_state
    }

    /// Leaves the selection: what is selected then is the row under the
    /// cursor alone.
    pub fn reset_offset(&mut self) {
        self.selection.move_to(self.selected());
    }

    /// Puts the cursor on `first` and the `count` rows from it on into the
    /// selection.
    pub fn select_from(&mut self, first: usize, count: usize) {
        self.selection = Selection::at(first);
        self.selection
            .extend_to(first.saturating_add(count.saturating_sub(1)));
    }

    pub fn set_list_len(&mut self, list_len: usize) {
        self.list_len = list_len;
    }

    /// The rows of the selection, from the first to the last.
    pub fn selection_range(&self) -> Option<RangeInclusive<usize>> {
        self.selection.rows(self.list_len)
    }

    /// The row under the cursor.
    pub fn selected(&self) -> Option<usize> {
        self.selection.cursor()
    }

    /// Puts the cursor on `index`. The selection is its row alone then.
    pub fn select(&mut self, index: Option<usize>) {
        self.selection.move_to(index);
    }

    /// Puts the cursor on `row`, however far it is from where the cursor
    /// was, and the row in the middle of the list, as far as the list goes.
    pub fn jump_to(&mut self, row: usize) {
        self.go_to(row);
        self.jumped = true;
    }

    /// Draws `list`, a line for each row and no frame around them, with the
    /// cursor where the selection has it. It is scrolled to the row the
    /// selection reaches to, where a key moved or which it took in, as in
    /// the window: the cursor itself may be out of sight then.
    pub fn render(&mut self, list: List, area: Rect, buf: &mut Buffer) {
        // the cursor is on a row the list has, and on none without rows
        let last = list.len().checked_sub(1);
        if self.selected() > last {
            self.selection.move_to(last);
        }
        let rows = usize::from(area.height).max(1);
        let mut offset = self.list_state.offset();
        if let Some(reach) = self.selection.reach().min(last) {
            if std::mem::take(&mut self.jumped) {
                let end = list.len().saturating_sub(rows);
                offset = reach.saturating_sub(rows / 2).min(end);
            }
            offset = offset.clamp((reach + 1).saturating_sub(rows), reach);
        }
        let seen = |cursor: &usize| (offset..offset + rows).contains(cursor);
        self.list_state.select(self.selected().filter(seen));
        *self.list_state.offset_mut() = offset;
        // the column of the cursor stays where the cursor is out of sight
        let list = list.highlight_spacing(HighlightSpacing::Always);
        self.drawn = Drawn::new(area, offset, iter::repeat_n(1, list.len()));
        StatefulWidget::render(list, area, buf, &mut self.list_state);
    }
}

/// Up and Down go round the list.
impl Navigate for ListNavigationState {
    fn cursor(&self) -> Option<usize> {
        self.selected()
    }

    fn rows(&self) -> usize {
        self.list_len
    }

    fn go_to(&mut self, row: usize) {
        self.select(Some(row));
        self.set_vertical_scroll_state();
    }

    fn selects(&self, row: usize) -> bool {
        self.selection.contains(row)
    }

    fn drawn(&self) -> &Drawn {
        &self.drawn
    }

    fn up(&mut self) {
        self.selection.up(self.list_len);
        self.set_vertical_scroll_state();
    }

    fn down(&mut self) {
        self.selection.down(self.list_len);
        self.set_vertical_scroll_state();
    }

    fn extend_down(&mut self) {
        self.selection.extend(self.list_len);
        self.set_vertical_scroll_state();
    }

    fn extend_up(&mut self) {
        self.selection.extend_up();
        self.set_vertical_scroll_state();
    }

    fn extend_to(&mut self, row: usize) {
        self.selection.extend_to(row);
        self.set_vertical_scroll_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(len: usize) -> ListNavigationState {
        let mut list = ListNavigationState::default();
        list.set_list_len(len);
        list.select(Some(0));
        list
    }

    #[test]
    fn rows_are_taken_into_the_selection_up_to_the_end_of_the_list() {
        let mut list = list(3);
        list.down();
        assert_eq!(list.selection_range(), Some(1..=1));
        list.extend_down();
        list.extend_down();
        assert_eq!(list.selection_range(), Some(1..=2));
        assert_eq!(list.selected(), Some(1));
        assert!(list.selects(2) && !list.selects(0));
    }

    #[test]
    fn a_cursor_that_moves_leaves_the_selection_whichever_way_it_moves() {
        let moves: [fn(&mut ListNavigationState); 6] = [
            |list| list.up(),
            |list| list.down(),
            |list| list.page_up(),
            |list| list.page_down(),
            |list| list.first(),
            |list| list.last(),
        ];
        for to in moves {
            let mut list = list(20);
            list.select(Some(8));
            list.extend_down();
            assert_eq!(list.selection_range(), Some(8..=9));
            to(&mut list);
            let cursor = list.selected().expect("a cursor");
            assert_eq!(list.selection_range(), Some(cursor..=cursor));
        }
    }

    #[test]
    fn a_page_is_as_far_as_the_list_goes() {
        let mut list = list(8);
        list.page_down();
        assert_eq!(list.selected(), Some(PAGE as usize));
        list.page_down();
        assert_eq!(list.selected(), Some(7));
        list.page_up();
        list.page_up();
        assert_eq!(list.selected(), Some(0));
    }

    #[test]
    fn rows_are_selected_from_a_first_one_on() {
        let mut list = list(6);
        list.select_from(2, 3);
        assert_eq!(list.selected(), Some(2));
        assert_eq!(list.selection_range(), Some(2..=4));
        list.select_from(4, 1);
        assert_eq!(list.selection_range(), Some(4..=4));
    }

    #[test]
    fn the_cursor_stays_on_a_row_the_drawn_list_has() {
        let area = Rect::new(0, 0, 10, 4);
        let mut buf = Buffer::empty(area);
        let mut list = list(5);
        list.select(Some(4));
        list.render(List::new(["a", "b"]), area, &mut buf);
        assert_eq!(list.selected(), Some(1));
        list.render(List::new(Vec::<&str>::new()), area, &mut buf);
        assert_eq!(list.selected(), None);
    }

    #[test]
    fn a_list_scrolls_to_the_row_taken_into_the_selection() {
        let mut list = list(5);
        let drawn = |list: &mut ListNavigationState| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 3, 2));
            let rows = List::new(["a", "b", "c", "d", "e"]).highlight_symbol("> ");
            list.render(rows, buf.area, &mut buf);
            buf
        };
        list.down();
        assert_eq!(drawn(&mut list), Buffer::with_lines(["  a", "> b"]));
        list.extend_down();
        assert_eq!(drawn(&mut list), Buffer::with_lines(["> b", "  c"]));
        list.extend_down();
        assert_eq!(drawn(&mut list), Buffer::with_lines(["  c", "  d"]));
        list.extend_up();
        assert_eq!(drawn(&mut list), Buffer::with_lines(["  a", "  b"]));
        list.up();
        assert_eq!(drawn(&mut list), Buffer::with_lines(["  b", "> c"]));
    }

    #[test]
    fn a_row_that_is_jumped_to_is_in_the_middle_as_far_as_the_list_goes() {
        let mut list = list(9);
        let mut first_shown = |row: usize| {
            list.jump_to(row);
            let mut buf = Buffer::empty(Rect::new(0, 0, 3, 5));
            list.render(List::new(["-"; 9]), buf.area, &mut buf);
            list.list_state.offset()
        };
        assert_eq!(first_shown(5), 3);
        assert_eq!(first_shown(4), 2, "it showed already");
        assert_eq!(first_shown(0), 0, "the list starts there");
        assert_eq!(first_shown(8), 4, "the list ends there");
    }
}
