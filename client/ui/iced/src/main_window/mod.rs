use iced::widget::{Button, Column, Container, Id, PaneGrid, Row, Scrollable, pane_grid, toggler};
use iced::{Alignment, Element, Length};
use niketsu_core::ui::{Action, Pane, sharing_note};

use super::message::Message;
use super::view::ViewModel;
use super::widget::playlist::{self, PlaylistWidget};
use super::widget::{Heading, chat, database, help, hinted, pane, rooms, search, settings};
use crate::message::PaneResized;
use crate::styling::{self, space as gap};

/// Extra grabbable space around the pane split, in pixels.
const RESIZE_LEEWAY: f32 = gap::M;

/// The two resizable halves of the main window.
#[derive(Debug, Clone, Copy)]
pub enum PaneKind {
    Chat,
    Controls,
}

pub fn view(view_model: &ViewModel) -> Element<'_, Message> {
    Container::new(
        PaneGrid::new(&view_model.panes, |_, kind, _| {
            pane_grid::Content::new(match kind {
                PaneKind::Chat => chat_pane(view_model),
                PaneKind::Controls => controls_pane(view_model),
            })
        })
        .on_resize(RESIZE_LEEWAY, |event| PaneResized(event).into())
        .spacing(gap::S),
    )
    .padding(gap::S)
    .into()
}

fn chat_pane(view_model: &ViewModel) -> Element<'_, Message> {
    Column::new()
        .push(
            Row::new()
                .push(settings::open_button())
                .push(search::searches(view_model.playlist_widget_state.plays()))
                .push(help::open_button())
                .spacing(gap::S)
                .wrap(),
        )
        .push(chat::view(&view_model.chat_widget_state))
        .spacing(gap::S)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// What the user does about themselves and the playing video: a switch
/// for being ready, and a button named by what it does for sharing and
/// for streaming, each disabled while core says there is nothing to share
/// or to stream. The row breaks where the pane is too narrow for it.
fn controls(view_model: &ViewModel) -> Element<'_, Message> {
    let ready = toggler(view_model.user().ready)
        .label(Action::SetReady.label())
        .on_toggle(|_| Action::SetReady.into());

    // sharing can always be stopped
    let (share_action, offered) = match view_model.is_sharing() {
        true => (Action::StopSharing, true),
        false => (Action::ShareVideo, view_model.can_share()),
    };
    let share = Button::new(share_action.label())
        .style(styling::plain)
        .on_press_maybe(offered.then(|| share_action.into()));

    let stream = view_model
        .can_stream()
        .then(|| Action::StreamFromUser.into());
    let stream = Button::new(Action::StreamFromUser.label())
        .style(styling::plain)
        .on_press_maybe(stream);

    Row::new()
        .push(hinted(ready, Action::SetReady))
        .push(hinted(share, share_action))
        .push(hinted(stream, Action::StreamFromUser))
        .spacing(gap::M)
        .align_y(Alignment::Center)
        .wrap()
        .into()
}

fn controls_pane(view_model: &ViewModel) -> Element<'_, Message> {
    let playlist = &view_model.playlist_widget_state;
    let heading = Heading::new(Pane::Playlist.title())
        .count(playlist.rows().len())
        .note(sharing_note(view_model.is_sharing()));
    // the steps along the playlist's history stand above it; what finds a
    // video in it is among the searches
    let steps = view_model.playlist_steps();
    let step = |action: Action, offered: bool| {
        let button = Button::new(action.label())
            .style(styling::plain)
            .on_press_maybe(offered.then(|| action.into()));
        hinted(button, action)
    };
    let find = Row::new()
        .push(step(Action::UndoPlaylistChange, steps.undo))
        .push(step(Action::RedoPlaylistChange, steps.redo))
        .spacing(gap::S)
        .wrap();
    // the scrollbar stands beside the rows, not over their notes
    let videos = Scrollable::new(PlaylistWidget::new(playlist))
        .spacing(gap::XS)
        .width(Length::Fill)
        .height(Length::Fill)
        .id(Id::new(playlist::SCROLL));
    let playlist = pane(
        heading,
        Column::new().push(find).push(videos).spacing(gap::S),
    );

    Column::new()
        .push(database::view(&view_model.database_widget_state))
        .push(rooms::view(&view_model.users_widget_state))
        .push(playlist)
        .push(controls(view_model))
        .width(Length::Fill)
        .spacing(gap::S)
        .into()
}
