//! What a key does: it is looked up in the keymap, and the action found is
//! performed here, in [`RatatuiView::perform`]. A line of the command line
//! ends up in the same place.

use crossterm::event::KeyEvent;
use niketsu_core::playlist::Video;
use niketsu_core::room::RoomName;
use niketsu_core::ui::{Action, LineError, RoomChange, SettingsChange, folder_to_add, typed_port};
use tracing::warn;

use crate::command;
use crate::handler::command::Command;
use crate::handler::full_name::FullName;
use crate::handler::help::Help;
use crate::handler::login::Login;
use crate::handler::media::MediaDir;
use crate::handler::options::Options;
use crate::handler::playlist::search::PlaylistSearch;
use crate::handler::playlist_browser::PlaylistBrowserOverlay;
use crate::handler::recently::Recently;
use crate::handler::search::BrowserSearch;
use crate::handler::settings::Settings;
use crate::handler::{OverlayState, State};
use crate::keymap::{self, Context, Key, Step};
use crate::theme::ThemeSelection;
use crate::view::{Mode, RatatuiView};
use crate::widget::footer::Feedback;
use crate::widget::login::LoginWidgetState;
use crate::widget::nav::Navigate;
use crate::widget::settings::Field;

impl RatatuiView {
    /// Takes a key press: performs the action the keymap binds the key to
    /// where the user is, and leaves a key it does not bind to the context.
    pub(crate) fn press(&mut self, event: KeyEvent) {
        let context = self.app.context();
        let bound = Key::of(&event).and_then(|key| keymap::lookup(context, key));
        match bound {
            Some((action, step)) => self.perform(action, step),
            None => self.unbound(context, event),
        }
        self.app.set_footer();
    }

    /// A key the keymap does not bind in `context`: text where text is
    /// written, nothing else. An overlay is left by the keys it binds to
    /// that, so that a slip of the finger closes nothing.
    fn unbound(&mut self, context: Context, event: KeyEvent) {
        let app = &mut self.app;
        match context {
            Context::Panes
            | Context::Users
            | Context::Chat
            | Context::Recently
            | Context::Playlist
            | Context::Menu
            | Context::Help
            | Context::FullName
            | Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme => {}
            Context::ChatInput => app.chat_input_widget_state.input(event),
            Context::HelpFilter => app.help_widget_state.input(event),
            Context::CommandLine => {
                app.command_input_widget_state.input(event);
                self.offer_completions();
            }
            Context::JoinRoom => app.login_widget_state.input(event),
            Context::Settings => app.settings_widget_state.input(event),
            Context::LibraryFolders => {
                app.media_widget_state.input(event);
                self.look_for_folders();
            }
            // back to typing, where the key does what it does there
            Context::FolderBrowser => {
                app.media_widget_state.stop_browsing();
                self.press(event);
            }
            Context::SavedPlaylists => app.playlist_browser_widget_state.input(event),
            Context::SearchLibrary => {
                let search = &mut app.browser_search_widget_state;
                search.select(Some(0));
                search.reset_offset();
                search.input(event);
                let query = search.get_input();
                app.search_browser(query);
            }
            Context::SearchPlaylist => {
                let search = &mut app.playlist_search_widget_state;
                search.select(Some(0));
                search.reset_offset();
                search.input(event);
                let query = search.get_input();
                app.search_playlist(query);
            }
        }
    }

    /// Does `action` where the user is. `step` is the way an action goes
    /// that steps through choices.
    ///
    /// An action that needs something the context does not have, a video
    /// under the cursor or a form to confirm, does nothing: only the
    /// command line can ask for it there.
    pub(crate) fn perform(&mut self, action: Action, step: Step) {
        use Context as C;

        // a choice from the menu closes it, and is made where it was opened
        let context = match self.app.context() {
            C::Menu if action != Action::Back => {
                self.app.reset_overlay();
                self.app.context()
            }
            context => context,
        };

        match action {
            Action::JoinRoom => match context {
                C::JoinRoom => self.join_room(),
                _ => {
                    // what was typed and not joined with is gone
                    let config = self.model.config.get_inner();
                    let theme = self.app.theme_config.theme_selection.theme();
                    self.app.login_widget_state = LoginWidgetState::new(&config, theme);
                    self.app.open(OverlayState::from(Login {}));
                }
            },
            Action::SetReady => self.model.user_ready_toggle(),
            Action::SendMessage => match context {
                C::ChatInput => {
                    let msg = self.app.chat_input_widget_state.get_input();
                    self.model.send_message(msg);
                    self.app.chat_input_widget_state.reset();
                }
                _ => self.transition_enter(State::ChatInput),
            },

            Action::ShareVideo => {
                if !self.model.video_share.get_inner() {
                    self.model.video_share_toggle();
                }
            }
            Action::StopSharing => {
                if self.model.video_share.get_inner() {
                    self.model.video_share_toggle();
                }
            }
            Action::StreamFromUser => self.model.video_file_request(),

            Action::Play => {
                if context == C::Playlist
                    && let Some(video) = self.app.playlist_widget_state.get_current_video()
                {
                    self.model.play(video.clone());
                }
            }
            Action::Remove => match context {
                C::Playlist => {
                    if let Some((first, last)) = self.app.playlist_widget_state.yank_clipboard() {
                        self.model.remove_videos(first..=last);
                        self.app.playlist_widget_state.reset_offset();
                    }
                }
                C::SearchPlaylist => {
                    let found = self.app.playlist_search_widget_state.get_selected();
                    self.model.remove_each(&found.unwrap_or_default());
                    self.close_playlist_search();
                }
                _ => {}
            },
            Action::Move => {
                if context == C::SearchPlaylist {
                    // below the cursor of the playlist, wherever they were
                    if let Some(videos) = self.app.playlist_search_widget_state.get_selected() {
                        let cursor = self.app.playlist_widget_state.selected();
                        self.model.place_videos(videos, cursor);
                    }
                    self.close_playlist_search();
                }
            }
            Action::AddToPlaylist => match context {
                C::Recently => {
                    let recent = self.app.recently_widget_state.get_selected();
                    self.add_below_cursor(recent.unwrap_or_default());
                }
                C::SearchLibrary => {
                    let found = self.app.browser_search_widget_state.get_selected();
                    let videos = found.iter().flatten().map(|v| v.file_name().into());
                    self.add_below_cursor(videos.collect());
                    self.close_library_search();
                }
                C::SavedPlaylists => {
                    let saved = self.app.playlist_browser_widget_state.get_playlist();
                    let videos = saved.iter().flat_map(|playlist| playlist.iter()).cloned();
                    self.add_below_cursor(videos.collect());
                    self.app.reset_overlay();
                    self.app.playlist_browser_widget_state.reset_all();
                }
                _ => {}
            },
            Action::UndoPlaylistChange => self.model.undo_playlist_change(),
            Action::RedoPlaylistChange => self.model.redo_playlist_change(),
            Action::AddFromClipboard => {
                if context == C::Playlist
                    && let Ok(name) = self.app.get_clipboard()
                {
                    self.add_below_cursor(vec![Video::from(name.as_str())]);
                }
            }
            Action::ExtendSelection => match context {
                C::Playlist => self.app.playlist_widget_state.increase_selection_offset(),
                C::Recently => self.app.recently_widget_state.increase_selection_offset(),
                C::SearchLibrary => {
                    let search = &mut self.app.browser_search_widget_state;
                    search.increase_selection_offset();
                }
                C::SearchPlaylist => {
                    let search = &mut self.app.playlist_search_widget_state;
                    search.increase_selection_offset();
                }
                _ => {}
            },
            Action::SearchPlaylist => {
                self.app.open(OverlayState::from(PlaylistSearch {}));
                self.app.search_playlist("".to_string());
            }
            Action::GoToPlaying => self.app.playlist_widget_state.jump_to_playing_video(),
            Action::GoToVideo => {
                if context == C::SearchPlaylist {
                    let found = self.app.playlist_search_widget_state.get_selected();
                    if let Some(video) = found.iter().flatten().next() {
                        self.app.playlist_widget_state.jump_to_video(video);
                    }
                    self.close_playlist_search();
                }
            }

            Action::OpenLibraryFolders => self.app.open(OverlayState::from(MediaDir {})),
            Action::AddLibraryFolder => match context {
                // while browsing, the folder under the cursor, which is in
                // the field, or with none the one listed
                C::LibraryFolders | C::FolderBrowser => {
                    let added = self.app.media_widget_state.push_path();
                    self.app.current_folder_search = None;
                    if added {
                        self.library_folders_changed();
                    }
                }
                _ => self.app.open(OverlayState::from(MediaDir {})),
            },
            // the folders under the field are those of what is typed, or
            // of the home folder
            Action::BrowseFolders => {
                if context != C::LibraryFolders {
                    self.app.open(OverlayState::from(MediaDir {}));
                }
                self.app.media_widget_state.browse();
                self.look_for_folders();
            }
            Action::RemoveLibraryFolder => {
                if context == C::LibraryFolders {
                    self.app.media_widget_state.remove_path();
                    self.library_folders_changed();
                }
            }
            Action::RescanLibrary => self.model.start_db_update(),
            Action::StopScan => self.model.stop_db_update(),
            Action::SearchLibrary => {
                self.app.open(OverlayState::from(BrowserSearch {}));
                self.app.search_browser("".to_string());
            }
            Action::ShowRecentlyAdded => self.open_recently(),
            Action::ChooseTimespan => match context {
                C::Recently => self.app.recently_widget_state.step_timespan(step),
                _ => self.open_recently(),
            },
            Action::OpenSavedPlaylists => {
                self.app.read_saved();
                self.app.open(OverlayState::from(PlaylistBrowserOverlay {}))
            }

            Action::OpenSettings => self.open_settings(self.app.settings_widget_state.field()),
            // the relay and the port are typed: asked for by name, the
            // settings open on their field
            Action::SetRelay => self.open_settings(Field::Relay),
            Action::SetPort => self.open_settings(Field::Port),
            Action::SetJoinOnStart => match context {
                C::SettingsJoinOnStart => {
                    self.app.settings_widget_state.toggle_join_on_start();
                    self.commit_switches();
                }
                _ => self.open_settings(Field::JoinOnStart),
            },
            Action::SetKeepSharing => match context {
                C::SettingsKeepSharing => {
                    self.app.settings_widget_state.toggle_keep_sharing();
                    self.commit_switches();
                }
                _ => self.open_settings(Field::KeepSharing),
            },
            Action::ChooseTheme => match context {
                C::SettingsTheme => {
                    self.app.settings_widget_state.step_theme(step);
                    self.set_theme(self.app.settings_widget_state.theme_selection());
                }
                _ => self.open_settings(Field::Theme),
            },
            Action::RestoreDefaults => {
                // core sets back what it keeps, the TUI its theme; an edit
                // of the relay or the port goes with them
                let config = self.model.config.get_inner();
                self.app.settings_widget_state.fill(&config);
                self.model.restore_defaults();
                self.set_theme(ThemeSelection::default());
            }

            Action::OpenHelp => {
                self.app.help_widget_state.show(context);
                self.app.open(OverlayState::from(Help {}));
            }
            // from anywhere but the help it opens the help, on the tab of
            // where the user was, with the filter to type into
            Action::FilterHelp => {
                if !matches!(context, C::Help | C::HelpFilter) {
                    self.app.help_widget_state.show(context);
                    self.app.open(OverlayState::from(Help {}));
                }
                self.app.help_widget_state.start_filter();
            }
            Action::OpenMenu => self.app.open(OverlayState::from(Options {})),
            Action::OpenCommandLine => {
                self.app.open(OverlayState::from(Command {}));
                self.app.command_input_widget_state.set_active(true);
                self.offer_completions();
            }
            Action::Complete => match context {
                C::CommandLine => self.app.command_input_widget_state.step(step),
                C::LibraryFolders => self.app.media_widget_state.step(step),
                _ => {}
            },
            Action::EarlierLines => {
                if context == C::CommandLine {
                    self.app.command_input_widget_state.recall(step);
                    self.offer_completions();
                }
            }
            Action::CopyVideos => {
                if context == C::Playlist {
                    self.app.playlist_widget_state.yank_clipboard();
                }
            }
            Action::PasteVideos => {
                if context == C::Playlist {
                    self.paste_videos();
                }
            }
            Action::ReverseSelection => {
                if context == C::Playlist
                    && let Some((first, last)) = self.app.playlist_widget_state.yank_clipboard()
                {
                    self.model.reverse_videos(first..=last);
                }
            }
            Action::CopyName => {
                if context == C::Playlist {
                    let video = self.app.playlist_widget_state.get_current_video();
                    let name = video.map(|video| video.as_str().to_string());
                    if let Some(name) = name
                        && let Err(err) = self.app.set_clipboard(&name)
                    {
                        warn!(?err, "Failed to copy file to clipboard");
                    }
                }
            }
            Action::ShowFullName => {
                if let Some(name) = self.name_under_cursor(context) {
                    self.show_full_name(name);
                }
            }
            Action::Quit => self.running = false,

            Action::MoveUp => match context {
                C::Panes => self.focus(self.app.current_state().above()),
                C::FolderBrowser => self.app.media_widget_state.step(Step::Back),
                _ => self.in_list(context, |list| list.up()),
            },
            Action::MoveDown => match context {
                C::Panes => self.focus(self.app.current_state().below()),
                C::FolderBrowser => self.app.media_widget_state.step(Step::Forward),
                _ => self.in_list(context, |list| list.down()),
            },
            // while browsing, out of the folder listed and into the one
            // under the cursor, as a file manager has the folder above to
            // the left
            Action::MoveLeft => match context {
                C::Panes => self.focus(self.app.current_state().left()),
                C::FolderBrowser if self.app.media_widget_state.go_up() => self.look_for_folders(),
                _ => {}
            },
            Action::MoveRight => match context {
                C::Panes => self.focus(self.app.current_state().right()),
                C::FolderBrowser if self.app.media_widget_state.go_in() => self.look_for_folders(),
                _ => {}
            },
            Action::PageUp => self.in_list(context, |list| list.page_up()),
            Action::PageDown => self.in_list(context, |list| list.page_down()),
            Action::MoveToFirst => self.in_list(context, |list| list.first()),
            Action::MoveToLast => self.in_list(context, |list| list.last()),
            Action::FocusNext => match context {
                C::Panes => self.focus(Some(self.app.current_state().next())),
                C::Users | C::Chat | C::ChatInput | C::Playlist => {
                    self.transition_enter(self.app.current_state().next())
                }
                C::JoinRoom => self.app.login_widget_state.next_state(),
                C::Settings
                | C::SettingsJoinOnStart
                | C::SettingsKeepSharing
                | C::SettingsTheme => self.app.settings_widget_state.next_field(),
                C::Help => self.app.help_widget_state.next_tab(),
                C::Menu
                | C::LibraryFolders
                | C::FolderBrowser
                | C::SearchLibrary
                | C::SearchPlaylist
                | C::Recently
                | C::SavedPlaylists
                | C::FullName
                | C::CommandLine
                | C::HelpFilter => {}
            },
            Action::FocusPrevious => match context {
                C::Panes => self.focus(Some(self.app.current_state().previous())),
                C::Users | C::Chat | C::ChatInput | C::Playlist => {
                    self.transition_enter(self.app.current_state().previous())
                }
                C::JoinRoom => self.app.login_widget_state.previous_state(),
                C::Settings
                | C::SettingsJoinOnStart
                | C::SettingsKeepSharing
                | C::SettingsTheme => self.app.settings_widget_state.previous_field(),
                C::Help => self.app.help_widget_state.previous_tab(),
                C::Menu
                | C::LibraryFolders
                | C::FolderBrowser
                | C::SearchLibrary
                | C::SearchPlaylist
                | C::Recently
                | C::SavedPlaylists
                | C::FullName
                | C::CommandLine
                | C::HelpFilter => {}
            },
            Action::Open => {
                if context == C::Panes {
                    self.enter_widget();
                }
            }
            Action::Confirm => match context {
                C::CommandLine => {
                    self.app.reset_overlay();
                    self.app.current_completion_search = None;
                    self.app.current_completion_folders = None;
                    let line = self.app.command_input_widget_state.confirm();
                    self.run_command(&line);
                }
                C::Settings
                | C::SettingsJoinOnStart
                | C::SettingsKeepSharing
                | C::SettingsTheme => self.confirm_settings(),
                C::HelpFilter => self.app.help_widget_state.stop_filter(false),
                _ => {}
            },
            Action::Back => match context {
                C::Panes => {}
                C::Users | C::Chat | C::ChatInput | C::Playlist => self.leave_widget(),
                C::CommandLine => {
                    self.app.reset_overlay();
                    self.app.current_completion_search = None;
                    self.app.current_completion_folders = None;
                    self.app.command_input_widget_state.reset();
                }
                C::LibraryFolders => {
                    self.app.reset_overlay();
                    self.app.current_folder_search = None;
                    self.app.media_widget_state.reset_all();
                }
                // back to typing, the path kept
                C::FolderBrowser => self.app.media_widget_state.stop_browsing(),
                C::SearchLibrary => self.close_library_search(),
                C::SearchPlaylist => self.close_playlist_search(),
                C::SavedPlaylists => {
                    self.app.reset_overlay();
                    self.app.playlist_browser_widget_state.reset_all();
                }
                C::Menu
                | C::JoinRoom
                | C::Settings
                | C::SettingsJoinOnStart
                | C::SettingsKeepSharing
                | C::SettingsTheme
                | C::Recently
                | C::Help => self.app.reset_overlay(),
                C::FullName => self.leave_full_name(),
                C::HelpFilter => self.app.help_widget_state.stop_filter(true),
            },
        }
    }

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
            Action::AddToPlaylist => self.add_below_cursor(vec![Video::from(value.as_str())]),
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

    /// Joins the room of the join form, under its username. Core keeps
    /// all three for the next start.
    fn join_room(&mut self) {
        self.app.reset_overlay();
        let (room, password, username) = self.app.login_widget_state.collect_input();
        self.model
            .join_room(username.into(), RoomName::from(room), password);
    }

    /// Takes over the relay and the port as the form has them, unless its
    /// port is not a port, and closes the form.
    fn confirm_settings(&mut self) {
        let Some(settings) = self.settings() else {
            return;
        };
        self.app.reset_overlay();
        self.change_settings(settings);
    }

    /// A switch of the settings was turned: that is a change of its own,
    /// which leaves the relay and the port as they are saved.
    fn commit_switches(&mut self) {
        let config = self.model.config.get_inner();
        let (auto_connect, auto_share) = self.app.settings_widget_state.switches();
        self.change_settings(SettingsChange {
            relay: config.relay,
            port: config.port,
            auto_connect,
            auto_share,
        });
    }

    /// The settings as the form has them, or nothing while its port is
    /// not a port.
    fn settings(&self) -> Option<SettingsChange> {
        let (relay, port, auto_connect, auto_share) =
            self.app.settings_widget_state.collect_input()?;
        Some(SettingsChange {
            relay,
            port,
            auto_connect,
            auto_share,
        })
    }

    /// Asks core for `settings`, unless they are the ones it has.
    fn change_settings(&mut self, settings: SettingsChange) {
        if settings != self.saved_settings() {
            self.model.change_settings(settings);
        }
    }

    /// The settings core has.
    fn saved_settings(&self) -> SettingsChange {
        let config = self.model.config.get_inner();
        SettingsChange {
            relay: config.relay,
            port: config.port,
            auto_connect: config.auto_connect,
            auto_share: config.auto_share,
        }
    }

    /// Opens the settings on `field`, showing what is saved.
    fn open_settings(&mut self, field: Field) {
        let config = self.model.config.get_inner();
        self.app.settings_widget_state.fill(&config);
        self.app.settings_widget_state.focus(field);
        self.app.open(OverlayState::from(Settings {}));
    }

    fn library_folders_changed(&mut self) {
        let folders = self.app.media_widget_state.get_paths();
        self.model
            .change_db_paths(folders.iter().map(Into::into).collect());
    }

    /// Adds `videos` to the playlist below the video under its cursor, and
    /// at its end while it has no cursor.
    fn add_below_cursor(&mut self, videos: Vec<Video>) {
        let cursor = self.app.playlist_widget_state.selected();
        self.model.add_videos(videos, cursor);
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

    /// Puts the copied or removed videos below the video under the cursor,
    /// and selects them.
    fn paste_videos(&mut self) {
        let playlist = &self.app.playlist_widget_state;
        let Some(videos) = playlist.get_clipboard() else {
            return;
        };
        let Some(first) = videos.first().cloned() else {
            return;
        };
        let pasted = videos.len();
        self.model.place_videos(videos, playlist.selected());

        // the model has the videos in their place already
        self.show_playlist();
        if let Some(first) = self.model.playlist.get_inner_arc().find(&first) {
            self.app.playlist_widget_state.select_from(first, pasted);
        }
    }

    /// Opens the recently added videos anew, on the time span picked
    /// last.
    fn open_recently(&mut self) {
        self.app.recently_widget_state.open();
        self.app.open(OverlayState::from(Recently {}));
    }

    fn close_library_search(&mut self) {
        self.app.reset_overlay();
        self.app.browser_search_widget_state.reset_all();
        self.app.reset_browser_search();
    }

    fn close_playlist_search(&mut self) {
        self.app.reset_overlay();
        self.app.playlist_search_widget_state.reset_all();
        self.app.reset_playlist_search();
    }

    /// The name of the row under the cursor of the list where the user is,
    /// whole, as the row shows it where it has the room.
    fn name_under_cursor(&self, context: Context) -> Option<String> {
        let app = &self.app;
        match context {
            Context::Playlist => {
                let video = app.playlist_widget_state.get_current_video();
                video.map(|video| video.as_str().to_string())
            }
            Context::SearchLibrary => app.browser_search_widget_state.name_under_cursor(),
            Context::SearchPlaylist => app.playlist_search_widget_state.name_under_cursor(),
            Context::Recently => app.recently_widget_state.name_under_cursor(),
            Context::SavedPlaylists => app.playlist_browser_widget_state.selected_title(),
            Context::LibraryFolders => {
                let folders = app.media_widget_state.get_paths();
                folders.get(app.media_widget_state.selected()?).cloned()
            }
            Context::FolderBrowser => {
                let folder = app.media_widget_state.under_cursor();
                folder.map(|folder| folder.path.clone())
            }
            Context::Panes
            | Context::Users
            | Context::Chat
            | Context::ChatInput
            | Context::Menu
            | Context::JoinRoom
            | Context::Settings
            | Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme
            | Context::FullName
            | Context::CommandLine
            | Context::Help
            | Context::HelpFilter => None,
        }
    }

    /// Shows `name` in full, on the overlay of its list if it has one.
    fn show_full_name(&mut self, name: String) {
        self.app.full_name_widget_state.set_name(name);
        let beneath = self.app.current_overlay_state.take().map(Box::new);
        self.app.open(OverlayState::from(FullName { beneath }));
    }

    /// Goes back from a name shown in full to its list, as it was.
    fn leave_full_name(&mut self) {
        match self.app.current_overlay_state.take() {
            Some(OverlayState::FullName(FullName {
                beneath: Some(beneath),
            })) => self.app.set_current_overlay_state(Some(*beneath)),
            _ => self.app.reset_overlay(),
        }
    }

    /// Moves the focus to `pane`, if there is one that way.
    fn focus(&mut self, pane: Option<State>) {
        if let Some(pane) = pane {
            self.transition(pane);
        }
    }

    fn leave_widget(&mut self) {
        self.app.set_mode(Mode::Normal);
        self.hover_highlight();
    }

    /// Moves the cursor of the list of `context`, if it has one.
    fn in_list(&mut self, context: Context, to: fn(&mut dyn Navigate)) {
        let app = &mut self.app;
        let list: &mut dyn Navigate = match context {
            Context::Users => &mut app.users_widget_state,
            Context::Chat => &mut app.chat_widget_state,
            Context::Recently => app.recently_widget_state.nav(),
            Context::Playlist => app.playlist_widget_state.nav(),
            Context::LibraryFolders => app.media_widget_state.nav(),
            Context::SearchLibrary => app.browser_search_widget_state.nav(),
            Context::SearchPlaylist => app.playlist_search_widget_state.nav(),
            Context::SavedPlaylists => app.playlist_browser_widget_state.nav(),
            Context::Help => &mut app.help_widget_state,
            Context::Panes
            | Context::ChatInput
            | Context::HelpFilter
            | Context::FolderBrowser
            | Context::Menu
            | Context::JoinRoom
            | Context::Settings
            | Context::SettingsJoinOnStart
            | Context::SettingsKeepSharing
            | Context::SettingsTheme
            | Context::FullName
            | Context::CommandLine => return,
        };
        to(list);
    }
}
