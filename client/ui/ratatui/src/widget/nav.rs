use std::ops::RangeInclusive;

use niketsu_core::ui::Selection;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{List, ListState, ScrollbarState, StatefulWidget};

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
    list_len: usize,
    vertical_scroll_state: ScrollbarState,
}

/// How far Page Up and Page Down move the cursor.
pub(super) const PAGE: usize = 5;

/// A list the cursor moves in.
pub trait Navigate {
    fn up(&mut self);
    fn down(&mut self);
    fn page_up(&mut self);
    fn page_down(&mut self);
    fn first(&mut self);
    fn last(&mut self);
    /// Takes the row below the selection into it. A list that selects one
    /// row at most takes none in.
    fn extend_down(&mut self) {}
    /// Takes the row above the selection into it, as `extend_down` does
    /// the one below.
    fn extend_up(&mut self) {}
}

impl ListNavigationState {
    pub fn set_vertical_scroll_state(&mut self) {
        if let Some(i) = self.selected() {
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

    /// Whether `row` is in the selection.
    pub fn selects(&self, row: usize) -> bool {
        self.selection.contains(row)
    }

    /// The row under the cursor.
    pub fn selected(&self) -> Option<usize> {
        self.selection.cursor()
    }

    /// Puts the cursor on `index`. The selection is its row alone then.
    pub fn select(&mut self, index: Option<usize>) {
        self.selection.move_to(index);
    }

    /// Draws `list` with the cursor where the selection has it.
    pub fn render(&mut self, list: List, area: Rect, buf: &mut Buffer) {
        self.list_state.select(self.selected());
        StatefulWidget::render(list, area, buf, &mut self.list_state);
        // ratatui keeps the cursor on a row the list it draws has, and off
        // a list without rows: the selection follows
        if self.list_state.selected() != self.selected() {
            self.selection.move_to(self.list_state.selected());
        }
    }
}

impl Navigate for ListNavigationState {
    fn up(&mut self) {
        self.selection.up(self.list_len);
        self.set_vertical_scroll_state();
    }

    fn down(&mut self) {
        self.selection.down(self.list_len);
        self.set_vertical_scroll_state();
    }

    fn page_up(&mut self) {
        if let Some(cursor) = self.selected() {
            self.select(Some(cursor.saturating_sub(PAGE)));
        }
        self.set_vertical_scroll_state();
    }

    fn page_down(&mut self) {
        if let Some(cursor) = self.selected() {
            let last = self.list_len.saturating_sub(1);
            self.select(Some(cursor.saturating_add(PAGE).min(last)));
        }
        self.set_vertical_scroll_state();
    }

    fn first(&mut self) {
        self.select(Some(0));
        self.set_vertical_scroll_state();
    }

    fn last(&mut self) {
        self.select(Some(self.list_len.saturating_sub(1)));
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
        assert_eq!(list.selected(), Some(PAGE));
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
}
