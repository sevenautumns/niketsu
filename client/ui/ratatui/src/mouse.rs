//! What the mouse does. Where the panes, the overlay and the rows of the
//! lists were drawn last says what the pointer is on. A click puts the user
//! there, as Tab and the arrows do, and is then looked up in the keymap like
//! a key, to be answered in [`RatatuiView::perform`].

use std::fmt;
use std::time::Instant;

use crossterm::Command;
#[cfg(windows)]
use crossterm::event::EnableMouseCapture;
use crossterm::event::MouseEvent;
use niketsu_core::ui::{Action, DOUBLE_CLICK};
use ratatui::layout::{Margin, Position};

use crate::handler::{OverlayState, State};
use crate::keymap::{self, Context, Key, Step};
use crate::view::RatatuiView;
use crate::widget::nav::Navigate;

/// Asks the terminal for the presses of the mouse and its wheel, wherever
/// on the screen. crossterm's own `EnableMouseCapture` asks for every move
/// of the pointer too, which nothing here is for; its
/// `DisableMouseCapture` ends this as well.
pub(crate) struct ReportClicks;

impl Command for ReportClicks {
    fn write_ansi(&self, f: &mut impl fmt::Write) -> fmt::Result {
        f.write_str("\x1b[?1000h\x1b[?1006h")
    }

    #[cfg(windows)]
    fn execute_winapi(&self) -> std::io::Result<()> {
        EnableMouseCapture.execute_winapi()
    }

    #[cfg(windows)]
    fn is_ansi_code_supported(&self) -> bool {
        false
    }
}

/// A row that was clicked: when, in which list, and the name on it. By its
/// name it is known again: the list may have changed since.
pub(crate) type Clicked = (Instant, Context, String);

impl RatatuiView {
    /// Takes what the mouse did, and says whether it was anything.
    pub(crate) fn point(&mut self, event: MouseEvent) -> bool {
        let Some(key) = Key::of_mouse(&event) else {
            return false;
        };
        let at = Position::new(event.column, event.row);
        match key {
            Key::WheelUp => self.scroll(at, -1),
            Key::WheelDown => self.scroll(at, 1),
            _ => self.click(at, key),
        }
        self.app.set_footer();
        true
    }

    /// What is at `at`: the open overlay, or a pane, entered or not, and
    /// nothing beside an overlay. Of the two lists of the library folders,
    /// the folders that fit are those browsed.
    fn under(&self, at: Position) -> Option<Context> {
        let app = &self.app;
        let folders = &app.media_widget_state;
        match &app.current_overlay_state {
            Some(_) if !app.overlay_area.contains(at) => None,
            Some(OverlayState::MediaDir) if folders.drawn().row_at(at).is_some() => {
                Some(Context::FolderBrowser)
            }
            Some(overlay) => Some(overlay.context()),
            None => app.panes.at(at).map(State::context),
        }
    }

    /// Moves the cursor of the list at `at` by `rows`. It stops at the ends
    /// of the list, where a key goes round, and enters no pane: the chat can
    /// be read while a message is written.
    fn scroll(&mut self, at: Position, rows: isize) {
        let Some(context) = self.under(at) else {
            return;
        };
        // a cursor that is hidden until its pane is entered goes on from
        // the edge of what shows, or the list would not move until it is there
        let hides = matches!(context, Context::Users | Context::Chat);
        let hidden = hides && self.app.context() != context;
        self.in_list(context, |list| match hidden {
            true => {
                if let Some(row) = list.drawn().beyond(rows < 0, list.rows()) {
                    list.go_to(row);
                }
            }
            false => list.go_by(rows),
        });
    }

    fn click(&mut self, at: Position, key: Key) {
        let last = self.clicked.take();
        let Some(context) = self.under(at) else {
            // beside an overlay, but for the footer, which says its keys
            let overlay = self.app.current_overlay_state.is_some();
            if overlay && !self.app.panes.footer.contains(at) {
                self.perform(Action::Back, Step::Forward);
            }
            return;
        };
        let Some(context) = self.go_there(context, at, key) else {
            return;
        };

        let name = self.name_under_cursor(context);
        let again = last.is_some_and(|(when, list, before)| {
            key == Key::Click
                && when.elapsed() < DOUBLE_CLICK
                && list == context
                && Some(before) == name
        });
        let key = match again {
            true => Key::DoubleClick,
            false => {
                self.clicked = name.map(|name| (Instant::now(), context, name));
                key
            }
        };
        if let Some((action, step)) = keymap::lookup(context, key) {
            self.perform(action, step);
        }
    }

    /// Puts the user where they clicked: into the pane, and on the row or
    /// the field at `at`. Says where that is, or nothing where there is
    /// neither; a right click asks for neither. An entry of the menu is done
    /// at once, and so is a click that extends the selection: no key reaches
    /// as far.
    fn go_there(&mut self, context: Context, at: Position, key: Key) -> Option<Context> {
        use Context as C;
        let app = &mut self.app;
        let area = app.overlay_area;
        match context {
            C::Menu => {
                let inside = area.inner(Margin::new(1, 1));
                let row = at.y.checked_sub(inside.y).filter(|_| inside.contains(at))?;
                let entry = keymap::listed(C::Menu).nth(usize::from(row))?;
                self.perform(entry.action, Step::Forward);
                None
            }
            C::JoinRoom => app.login_widget_state.focus_at(area, at).then_some(context),
            // what a click does there depends on the field
            C::Settings => {
                let on_field = app.settings_widget_state.focus_at(area, at);
                on_field.then(|| app.context())
            }
            C::Help if app.help_widget_state.filter_area().contains(at) => {
                app.help_widget_state.start_filter();
                None
            }
            // a tab back on its left half, on to the next on the right
            C::Help if app.help_widget_state.tab_area().contains(at) => {
                let middle = area.x + area.width / 2;
                let turn = match at.x < middle {
                    true => Action::FocusPrevious,
                    false => Action::FocusNext,
                };
                self.perform(turn, Step::Forward);
                None
            }
            C::LibraryFolders if app.media_widget_state.field_area().contains(at) => {
                app.media_widget_state.stop_browsing();
                None
            }
            _ => {
                if let Some(pane) = app.panes.at(at).filter(|pane| pane.context() == context) {
                    self.transition_enter(pane);
                }
                let mut on_row = false;
                self.in_list(context, |list| match list.drawn().row_at(at) {
                    Some(row) if key == Key::CtrlClick => list.extend_to(row),
                    // what is selected stays so, as in the window
                    Some(row) if key == Key::RightClick && list.selects(row) => {}
                    Some(row) => {
                        list.go_to(row);
                        on_row = true;
                    }
                    None => {}
                });
                (on_row || key == Key::RightClick).then_some(context)
            }
        }
    }
}
