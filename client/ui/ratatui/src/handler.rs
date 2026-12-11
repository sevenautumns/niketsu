use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::widgets::{Clear, StatefulWidget};

use crate::keymap::Context;
use crate::view::App;
use crate::widget::OverlayWidgetState;
use crate::widget::command::{CommandInputWidget, CompletionWidget};
use crate::widget::full_name::FullNameWidget;
use crate::widget::help::HelpWidget;
use crate::widget::login::LoginWidget;
use crate::widget::media::MediaDirWidget;
use crate::widget::options::OptionsWidget;
use crate::widget::playlist_browser::PlaylistBrowserWidget;
use crate::widget::recently::RecentlyWidget;
use crate::widget::search::SearchWidget;
use crate::widget::settings::SettingsWidget;

/// A pane of the main screen that takes the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Chat,
    ChatInput,
    Users,
    Playlist,
}

impl State {
    /// The pane the focus moves on to: round the screen through every
    /// pane, the field a message is written in after the chat it is for.
    pub fn next(self) -> State {
        match self {
            State::Users => State::Playlist,
            State::Playlist => State::Chat,
            State::Chat => State::ChatInput,
            State::ChatInput => State::Users,
        }
    }

    /// The pane the focus moves back to: the way of [`next`](Self::next),
    /// the other way round.
    pub fn previous(self) -> State {
        match self {
            State::Users => State::ChatInput,
            State::ChatInput => State::Chat,
            State::Chat => State::Playlist,
            State::Playlist => State::Users,
        }
    }

    pub fn above(self) -> Option<State> {
        match self {
            State::Chat => Some(State::Users),
            State::ChatInput => Some(State::Chat),
            State::Users | State::Playlist => None,
        }
    }

    pub fn below(self) -> Option<State> {
        match self {
            State::Users => Some(State::Chat),
            State::Chat => Some(State::ChatInput),
            State::ChatInput | State::Playlist => None,
        }
    }

    pub fn left(self) -> Option<State> {
        match self {
            State::Playlist => Some(State::Chat),
            State::Users | State::Chat | State::ChatInput => None,
        }
    }

    pub fn right(self) -> Option<State> {
        match self {
            State::Users | State::Chat | State::ChatInput => Some(State::Playlist),
            State::Playlist => None,
        }
    }

    /// Where the user is once they have entered the pane.
    pub fn context(self) -> Context {
        match self {
            State::Chat => Context::Chat,
            State::ChatInput => Context::ChatInput,
            State::Users => Context::Users,
            State::Playlist => Context::Playlist,
        }
    }
}

/// What is drawn above the panes.
#[derive(Debug, Clone)]
pub enum OverlayState {
    Login,
    Settings,
    BrowserSearch,
    PlaylistSearch,
    Option,
    MediaDir,
    Recently,
    PlaylistBrowser,
    /// A name of a list shown in full, on the overlay of that list if it
    /// has one: the list stays as it was beneath, and Back goes back to it.
    FullName(Option<Box<OverlayState>>),
    Help,
    Command,
}

impl OverlayState {
    /// Where the user is while the overlay is open. The settings say it for
    /// themselves: it depends on the field.
    pub fn context(&self) -> Context {
        match self {
            OverlayState::Login => Context::JoinRoom,
            OverlayState::Settings => Context::Settings,
            OverlayState::BrowserSearch => Context::SearchLibrary,
            OverlayState::PlaylistSearch => Context::SearchPlaylist,
            OverlayState::Option => Context::Menu,
            OverlayState::MediaDir => Context::LibraryFolders,
            OverlayState::Recently => Context::Recently,
            OverlayState::PlaylistBrowser => Context::SavedPlaylists,
            OverlayState::FullName(_) => Context::FullName,
            OverlayState::Help => Context::Help,
            OverlayState::Command => Context::CommandLine,
        }
    }

    /// Draws the overlay over the panes.
    pub fn render(&self, frame: &mut Frame, app: &mut App) {
        match self {
            OverlayState::Login => over(frame, LoginWidget {}, &mut app.login_widget_state),
            OverlayState::Settings => {
                over(frame, SettingsWidget {}, &mut app.settings_widget_state)
            }
            OverlayState::BrowserSearch => over(
                frame,
                SearchWidget::default(),
                &mut app.browser_search_widget_state,
            ),
            OverlayState::PlaylistSearch => over(
                frame,
                SearchWidget::default(),
                &mut app.playlist_search_widget_state,
            ),
            OverlayState::Option => over(frame, OptionsWidget {}, &mut app.options_widget_state),
            OverlayState::MediaDir => over(frame, MediaDirWidget {}, &mut app.media_widget_state),
            OverlayState::Recently => over(frame, RecentlyWidget, &mut app.recently_widget_state),
            OverlayState::PlaylistBrowser => over(
                frame,
                PlaylistBrowserWidget {},
                &mut app.playlist_browser_widget_state,
            ),
            OverlayState::FullName(beneath) => {
                if let Some(beneath) = beneath {
                    beneath.render(frame, app);
                }
                over(frame, FullNameWidget {}, &mut app.full_name_widget_state);
            }
            OverlayState::Help => over(frame, HelpWidget {}, &mut app.help_widget_state),
            // the line in place of the footer, and above it what fits what
            // is typed
            OverlayState::Command => {
                let area = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Min(0), Constraint::Length(1)].as_ref())
                    .split(frame.area());

                let state = &mut app.command_input_widget_state;
                if let Some(list) = state.list_area(frame.area()) {
                    frame.render_stateful_widget(CompletionWidget, list, state);
                }
                frame.render_stateful_widget(CommandInputWidget {}, area[1], state);
            }
        }
    }
}

/// Draws `widget` where its state says the overlay lies, over what is
/// beneath.
fn over<W>(frame: &mut Frame, widget: W, state: &mut W::State)
where
    W: StatefulWidget,
    W::State: OverlayWidgetState,
{
    let area = state.area(frame.area());
    frame.render_widget(Clear, area);
    frame.render_stateful_widget(widget, area, state);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANES: [State; 4] = [State::Users, State::Playlist, State::Chat, State::ChatInput];

    #[test]
    fn the_focus_goes_round_through_every_pane_and_back_the_same_way() {
        for start in PANES {
            let mut seen = vec![start];
            let mut pane = start.next();
            while pane != start {
                assert!(!seen.contains(&pane), "{pane:?} twice from {start:?}");
                seen.push(pane);
                pane = pane.next();
            }
            assert_eq!(seen.len(), PANES.len(), "from {start:?}");
            assert_eq!(start.next().previous(), start);
            assert_eq!(start.previous().next(), start);
        }
    }

    #[test]
    fn the_message_field_comes_after_the_chat() {
        assert_eq!(State::Chat.next(), State::ChatInput);
    }
}
