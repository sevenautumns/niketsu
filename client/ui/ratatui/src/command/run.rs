//! What a line of the command line does once it is confirmed, and what is
//! offered for it while it is typed.

use niketsu_core::playlist::Video;
use niketsu_core::room::RoomName;
use niketsu_core::ui::{
    Action, FolderSearch, LineError, RoomChange, SettingsChange, folder_to_add, typed_port,
};

use super::widget::{About, Search};
use super::{Fits, Names, Typing};
use crate::command;
use crate::keymap::{Context, Step};
use crate::view::RatatuiView;
use crate::widget::footer::Feedback;

impl RatatuiView {
    /// Runs a line of the command line: an action by its name, and what
    /// to do it to after it (`command::arguments`). A name with a space in
    /// it is written in double quotes where another follows it: `join
    /// "movie night" secret`. What an action needs and is not given, or
    /// cannot be done to, is an error. The footer says briefly that the
    /// line ran, or why not.
    pub(crate) fn run_command(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let done = match command::typed(line) {
            None => {
                let word = line.split_whitespace().next().unwrap_or_default();
                Err(LineError::NoAction(word.to_string()))
            }
            Some((action, rest)) => self.do_to(action, rest),
        };
        self.app.set_footer();
        let feedback = match done {
            Ok(()) => Feedback::ran(line.trim()),
            Err(error) => Feedback::failed(error.sentence()),
        };
        self.app.footer_widget_state.show(feedback);
    }

    /// Does `action` to `rest`, what was typed after its name: a value for
    /// each of its parameters. An action all of whose parameters may be
    /// left off, and are, does what its key does.
    fn do_to(&mut self, action: Action, rest: &str) -> Result<(), LineError> {
        let given = command::arguments(action, rest)?;
        command::needed(action, &given)?;
        let [value, second] = [0, 1].map(|at| given.get(at).cloned().unwrap_or_default());
        if given.is_empty() {
            self.perform(action, Step::Forward);
            return Ok(());
        }
        match action {
            Action::SendMessage => self.model.send_message(value),
            Action::JoinRoom => self.change_room(&value, &second),
            Action::Play => {
                let video = self.in_playlist(&value)?;
                self.model.play(video);
            }
            Action::Remove => {
                let video = self.in_playlist(&value)?;
                self.model.remove_each(&[video]);
            }
            Action::GoToVideo => {
                let video = self.in_playlist(&value)?;
                self.app.playlist_widget_state.jump_to_video(&video);
            }
            // a position counts from 1
            Action::Move => {
                let video = self.in_playlist(&value)?;
                let count = self.model.playlist.get_inner_arc().len();
                let to = second
                    .parse::<usize>()
                    .ok()
                    .filter(|to| (1..=count).contains(to))
                    .ok_or(LineError::NoPosition(second.clone()))?;
                self.move_to(&video, to - 1);
            }
            Action::AddToPlaylist => {
                let video = Video::named(&value).ok_or(LineError::NotAVideo(value.clone()))?;
                self.add_below_cursor(vec![video]);
            }
            Action::AddLibraryFolder => {
                let mut folders = self.model.config.get_inner().media_dirs;
                if let Some(folder) = folder_to_add(&value, &folders) {
                    folders.push(folder);
                    self.model
                        .change_db_paths(folders.iter().map(Into::into).collect());
                }
            }
            Action::RemoveLibraryFolder => {
                let mut folders = self.model.config.get_inner().media_dirs;
                let Some(at) = folders.iter().position(|folder| *folder == value) else {
                    return Err(LineError::NoFolder(value));
                };
                folders.remove(at);
                self.model
                    .change_db_paths(folders.iter().map(Into::into).collect());
            }
            Action::SetRelay => {
                self.change_settings(SettingsChange {
                    relay: value,
                    ..self.saved_settings()
                });
            }
            Action::SetPort => {
                let port = typed_port(&value).ok_or(LineError::NoPort(value.clone()))?;
                self.change_settings(SettingsChange {
                    port,
                    ..self.saved_settings()
                });
            }
            Action::ChooseTheme => {
                let theme = command::theme(&value).ok_or(LineError::NoTheme(value.clone()))?;
                self.set_theme(theme);
            }
            Action::ChooseTimespan => {
                let timespan =
                    command::timespan(&value).ok_or(LineError::NoTimespan(value.clone()))?;
                if self.app.context() != Context::Recently {
                    self.open_recently();
                }
                self.app.recently_widget_state.set_timespan(timespan);
            }
            Action::SearchLibrary => {
                self.perform(action, Step::Forward);
                self.app.browser_search_widget_state.fill(&value);
                self.app.search_browser(value);
            }
            Action::SearchPlaylist => {
                self.perform(action, Step::Forward);
                self.app.playlist_search_widget_state.fill(&value);
                self.app.search_playlist(value);
            }
            _ => self.perform(action, Step::Forward),
        }
        Ok(())
    }

    /// The video of the playlist called `name`.
    fn in_playlist(&self, name: &str) -> Result<Video, LineError> {
        let video = Video::from(name);
        let playlist = self.model.playlist.get_inner_arc();
        match playlist.find(&video) {
            Some(_) => Ok(video),
            None => Err(LineError::NoVideo(name.to_string())),
        }
    }

    fn change_room(&mut self, room: &str, password: &str) {
        self.model.change_room(RoomChange {
            room: RoomName::from(room),
            password: password.to_string(),
        });
    }

    /// Moves the video called `video` to `position`, counted from 0.
    fn move_to(&mut self, video: &Video, position: usize) {
        let Some(from) = self.model.playlist.get_inner_arc().find(video) else {
            return;
        };
        // core counts in the playlist as it is before the move, in which
        // the videos behind this one are one place further down
        let to = match position > from {
            true => position.saturating_add(1),
            false => position,
        };
        self.model.move_videos(from..=from, to);
    }

    /// Lists above the command line what fits what is typed into it: the
    /// actions, or what the action typed can be done to, as the TUI has
    /// them now. The videos of the library are searched for first.
    pub(crate) fn offer_completions(&mut self) {
        let line = self.app.command_input_widget_state.get_input();
        let playlist = self.model.playlist.get_inner_arc();
        let config = self.model.config.get_inner_arc();
        let names = Names {
            playlist: &playlist,
            folders: &config.media_dirs,
        };
        // once the line names an action, the list says what it takes, and
        // which of that is typed
        let (title, about) = match command::typing(&line) {
            Typing::Action { .. } => (Action::OpenCommandLine.label(), None),
            Typing::Argument { action, index, .. } => {
                let typing = (index < action.parameters().len()).then_some(index);
                (action.label(), Some(About { action, typing }))
            }
        };
        let state = &mut self.app.command_input_widget_state;
        match command::fits(&line, names) {
            Fits::These(candidates) => state.offer(title, about, candidates),
            Fits::Nothing => state.offer_nothing(title, about),
            Fits::Library { from, query } => {
                let library = self.model.file_database.get_inner();
                state.wait(
                    title,
                    about,
                    from,
                    Search::Library(library.fuzzy_search(query)),
                );
            }
            Fits::Folders { from, typed } => {
                state.wait(
                    title,
                    about,
                    from,
                    Search::Folders(FolderSearch::new(typed)),
                );
            }
        }
    }
}
