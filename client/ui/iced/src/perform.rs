//! What an action does in the window: every [`Action`] core knows is
//! answered here, in [`ViewModel::perform`], by one match without a
//! wildcard. A new action does not compile until it has an arm.
//!
//! A control that needs no more than its action sends the action as its
//! message. An action that needs something the place does not have, a
//! picked video or an open form, does nothing or opens the place where its
//! control is.

use std::path::PathBuf;

use iced::Task;
use iced::advanced::widget::operate;
use iced::advanced::widget::operation::focusable::unfocus;
use niketsu_core::playlist::Video;
use niketsu_core::room::RoomName;
use niketsu_core::ui::{Action, SettingsChange};

use crate::config::IcedConfig;
use crate::message::Message;
use crate::view::ViewModel;
use crate::widget::operation::reveal;
use crate::widget::playlist::message::AddVideo;
use crate::widget::search::Search;
use crate::widget::search::message::{SavedPlaylistsRead, search};
use crate::widget::{browse, help, playlist, settings};

/// The answer to an action the window does not offer: an extra of the TUI,
/// or a way to move around that the window leaves to the mouse. For an
/// action of the core set it is a gap, and its row of `client/ui/DESIGN.md`
/// §3 says "no".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

/// Where the user is: in the main window, or in the modal that lies on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Window,
    Settings,
    /// A search, of the library, of the playlist or of the saved
    /// playlists, or the recently added videos.
    Search(Search),
    /// The menu of a playlist video.
    VideoMenu,
    /// A name a list cuts, shown in full: it lies on where it was asked
    /// for.
    FullName,
    Help,
}

impl ViewModel {
    /// Whether the window offers `action` now. Of two actions that share a
    /// key in the table of shortcuts, it offers the one its control
    /// shows.
    pub fn offers(&self, action: Action) -> bool {
        match action {
            Action::ShareVideo => !self.is_sharing(),
            Action::StopSharing => self.is_sharing(),
            Action::RescanLibrary => !self.database_widget_state.scanning(),
            Action::StopScan => self.database_widget_state.scanning(),
            _ => true,
        }
    }

    pub fn place(&self) -> Place {
        match self.full_name {
            Some(_) => Place::FullName,
            None => self.opened(),
        }
    }

    /// What lies on the window, beneath a name shown in full.
    pub fn opened(&self) -> Place {
        if self.help.is_open() {
            Place::Help
        } else if self.settings_widget_state.is_active() {
            Place::Settings
        } else if self.file_search_widget_state.is_active() {
            Place::Search(Search::Library)
        } else if self.playlist_search_widget_state.is_active() {
            Place::Search(Search::Playlist)
        } else if self.recently_added_widget_state.is_active() {
            Place::Search(Search::Recent)
        } else if self.saved_playlists_widget_state.is_active() {
            Place::Search(Search::Saved)
        } else if self.playlist_widget_state.menu_open() {
            Place::VideoMenu
        } else {
            Place::Window
        }
    }

    /// Does `action` where the user is.
    pub fn perform(&mut self, action: Action) -> Result<Task<Message>, Unsupported> {
        let place = self.place();
        match action {
            Action::JoinRoom => match place {
                Place::Settings => self.join_room(),
                _ => self.open_settings(),
            },
            Action::SetReady => self.model.user_ready_toggle(),
            Action::SendMessage => {
                if let Some(message) = self.chat_widget_state.take_message() {
                    self.model.send_message(message);
                }
            }

            Action::ShareVideo => {
                if !self.is_sharing() {
                    self.model.video_share_toggle();
                }
            }
            Action::StopSharing => {
                if self.is_sharing() {
                    self.model.video_share_toggle();
                }
            }
            Action::StreamFromUser => self.model.video_file_request(),

            Action::Play => {
                if let Some(video) = self.video_played(place) {
                    self.model.play(video);
                }
            }
            Action::Remove => {
                let videos = self.videos_acted_on(place);
                self.model.remove_each(&videos);
            }
            // videos are moved by dragging them: where they are dropped
            // says where they go, which the action alone does not
            Action::Move => {}
            Action::AddToPlaylist => match place {
                // what a search for a name found, videos of the library or
                // the videos of a saved playlist: once they are added the
                // search has done its part and closes, as in the TUI
                Place::Search(of @ (Search::Library | Search::Saved)) => {
                    if self.search(of).has_selected() {
                        let found = self.search(of).selected();
                        self.search_mut(of).close();
                        self.add_below_picked(found);
                    }
                }
                // the recently added videos stay, to add more of them, as
                // their overlay does in the TUI
                Place::Search(of @ Search::Recent) => {
                    let recent = self.search(of).selected();
                    self.add_below_picked(recent);
                }
                Place::Search(Search::Playlist)
                | Place::Window
                | Place::Settings
                | Place::VideoMenu
                | Place::FullName
                | Place::Help => {}
            },
            Action::AddFromClipboard => {
                if place == Place::Window {
                    let add = |name: String| Task::done(AddVideo::named(&name).into());
                    return Ok(iced::clipboard::read().and_then(add));
                }
            }
            Action::ExtendSelection => match place {
                Place::Window => {
                    self.playlist_widget_state.extend();
                    return Ok(reveal(playlist::LIST));
                }
                // the playlist goes to one found video
                Place::Search(of) if of.selects_several() => {
                    self.search_mut(of).extend();
                    return Ok(reveal(of.list()));
                }
                Place::Search(_)
                | Place::Settings
                | Place::VideoMenu
                | Place::FullName
                | Place::Help => {}
            },
            Action::SearchPlaylist => return Ok(self.open_search(Search::Playlist)),
            // the button for it is in the window, above the playlist
            Action::GoToPlaying => {
                if place == Place::Window {
                    self.playlist_widget_state.go_to_playing();
                    return Ok(reveal(playlist::LIST));
                }
            }
            // the buttons for them are in the window, above the playlist;
            // the playlist shows the step once the room has taken it
            Action::UndoPlaylistChange => self.model.undo_playlist_change(),
            Action::RedoPlaylistChange => self.model.redo_playlist_change(),
            // the found video under the cursor: the search has done its
            // part and closes
            Action::GoToVideo => {
                let of = Search::Playlist;
                if place == Place::Search(of)
                    && let Some(found) = self.search(of).selected().first()
                {
                    self.search_mut(of).close();
                    self.playlist_widget_state.go_to(found);
                    return Ok(reveal(playlist::LIST));
                }
            }

            // the library folders are a part of the settings
            Action::OpenLibraryFolders => self.open_settings(),
            Action::AddLibraryFolder => match place {
                Place::Settings => {
                    if let Some(folder) = self.settings_widget_state.take_folder() {
                        let mut folders = self.settings_widget_state.folders().to_vec();
                        folders.push(folder);
                        self.change_folders(folders);
                    }
                }
                _ => self.open_settings(),
            },
            // the system's dialog, from the button beside "Add folder"
            Action::BrowseFolders => match place {
                Place::Settings => return Ok(browse::open(self)),
                _ => self.open_settings(),
            },
            // which folder is said by the button on its row, `RemoveFolder`
            Action::RemoveLibraryFolder => {
                if place != Place::Settings {
                    self.open_settings();
                }
            }
            Action::RescanLibrary => self.model.start_db_update(),
            Action::StopScan => self.model.stop_db_update(),
            Action::SearchLibrary => return Ok(self.open_search(Search::Library)),
            Action::ShowRecentlyAdded => return Ok(self.open_search(Search::Recent)),
            // which time span is said by the list of them, `TimespanChange`
            Action::ChooseTimespan => {
                if place != Place::Search(Search::Recent) {
                    return Ok(self.open_search(Search::Recent));
                }
            }
            Action::OpenSavedPlaylists => return Ok(self.open_search(Search::Saved)),

            Action::OpenSettings => self.open_settings(),
            // the relay and the port are typed, and Enter in either field
            // takes over both: asked for elsewhere, the settings open on
            // the field
            Action::SetRelay => match place {
                Place::Settings => self.take_over_reached(),
                _ => return Ok(self.open_settings_on(settings::RELAY)),
            },
            Action::SetPort => match place {
                Place::Settings => self.take_over_reached(),
                _ => return Ok(self.open_settings_on(settings::PORT)),
            },
            // a switch is a change of its own, which leaves the relay and
            // the port as they are kept
            Action::SetJoinOnStart => {
                self.settings_widget_state.toggle_join_on_start();
                self.change_settings();
            }
            Action::SetKeepSharing => {
                self.settings_widget_state.toggle_keep_sharing();
                self.change_settings();
            }
            // which theme is said by the list of them, `ThemeChange`
            Action::ChooseTheme => {
                if place != Place::Settings {
                    self.open_settings();
                }
            }
            Action::RestoreDefaults => {
                // core sets back what it keeps, the window its theme; what
                // was typed as the relay or the port goes with them
                self.settings_widget_state.drop_reached();
                self.model.restore_defaults();
                self.iced_config.theme = IcedConfig::default().theme;
                self.save_own();
            }

            Action::OpenHelp => return Ok(self.help.open()),
            // the field of the filter has the keyboard while the help is
            // open; the action puts it back there
            Action::FilterHelp => {
                if place == Place::Help {
                    return Ok(iced::widget::operation::focus(iced::widget::Id::new(
                        help::FILTER,
                    )));
                }
            }

            // what only the TUI offers
            Action::OpenMenu
            | Action::OpenCommandLine
            | Action::CopyVideos
            | Action::PasteVideos
            | Action::ReverseSelection
            | Action::CopyName
            | Action::Quit => return Err(Unsupported),

            // of the row under the cursor of the playlist or of a search,
            // and of the one video its menu is about
            Action::ShowFullName => {
                let named = |video: Video| video.as_str().to_string();
                let name = match place {
                    Place::Window => self.playlist_widget_state.picked_video().map(named),
                    Place::VideoMenu => {
                        let only = self.playlist_widget_state.only_picked_video();
                        if only.is_some() {
                            self.playlist_widget_state.close_menu();
                        }
                        only.map(named)
                    }
                    Place::Search(of) => self.search(of).name_under_cursor(),
                    Place::Settings | Place::FullName | Place::Help => None,
                };
                if let Some(name) = name {
                    self.full_name = Some(name);
                    // what is typed goes to no field beneath it
                    return Ok(operate(unfocus()));
                }
            }

            // the cursor of the list the user is at: of the playlist in the
            // window, of the found videos in a search
            Action::MoveUp => match place {
                Place::Window => {
                    self.playlist_widget_state.up();
                    return Ok(reveal(playlist::LIST));
                }
                Place::Search(of) => {
                    self.search_mut(of).up();
                    return Ok(reveal(of.list()));
                }
                Place::Settings | Place::VideoMenu | Place::FullName | Place::Help => {}
            },
            Action::MoveDown => match place {
                Place::Window => {
                    self.playlist_widget_state.down();
                    return Ok(reveal(playlist::LIST));
                }
                Place::Search(of) => {
                    self.search_mut(of).down();
                    return Ok(reveal(of.list()));
                }
                Place::Settings | Place::VideoMenu | Place::FullName | Place::Help => {}
            },
            // for the rest the window is moved around in by the mouse, and
            // by the keys iced gives its own widgets
            Action::MoveLeft
            | Action::MoveRight
            | Action::PageUp
            | Action::PageDown
            | Action::MoveToFirst
            | Action::MoveToLast
            | Action::FocusNext
            | Action::FocusPrevious
            | Action::Open
            | Action::EarlierLines => return Err(Unsupported),
            // the button beside the relay and the port, as Enter in either
            Action::Confirm => match place {
                Place::Settings => self.take_over_reached(),
                _ => return Err(Unsupported),
            },
            // in the field of the folders, which the key asks for
            Action::Complete => {
                if place == Place::Settings {
                    self.settings_widget_state.fill_in_next();
                }
            }
            Action::Back => match place {
                Place::Window => {}
                Place::Settings => self.settings_widget_state.close(),
                Place::Search(of) => self.search_mut(of).close(),
                Place::VideoMenu => self.playlist_widget_state.close_menu(),
                // back to where it was asked for, with the keyboard in the
                // field of a search, as it was
                Place::FullName => {
                    self.full_name = None;
                    if let Place::Search(of) = self.place()
                        && let Some(field) = of.query()
                    {
                        let field = iced::widget::Id::new(field);
                        return Ok(iced::widget::operation::focus(field));
                    }
                }
                Place::Help => self.help.close(),
            },
        }
        Ok(Task::none())
    }

    /// Opens a search with nothing typed, with the cursor in its field if
    /// it has one.
    fn open_search(&mut self, of: Search) -> Task<Message> {
        self.search_mut(of).open();
        let found = search(of, self);
        let field = of.query().map(iced::widget::Id::new);
        let focus = field.map(iced::widget::operation::focus);
        // the saved playlists are read again: one saved in this run is there
        let read = (of == Search::Saved).then(|| {
            Task::perform((self.read_saved)(), |saved| {
                SavedPlaylistsRead(saved).into()
            })
        });
        Task::batch([found].into_iter().chain(focus).chain(read))
    }

    /// Opens the settings, with the join form as core has it: what was
    /// typed and not joined with is gone.
    fn open_settings(&mut self) {
        let config = self.model.config.get_inner_arc();
        self.settings_widget_state.open(&config);
    }

    /// Opens the settings with the cursor in the field `id`.
    fn open_settings_on(&mut self, id: &'static str) -> Task<Message> {
        self.open_settings();
        iced::widget::operation::focus(iced::widget::Id::new(id))
    }

    /// Takes over the relay and the port as they are typed, unless the
    /// port is not a port or both are the ones core has.
    fn take_over_reached(&mut self) {
        if self.settings_widget_state.take_over_reached() {
            self.change_settings();
        }
    }

    /// Asks core for the settings as the form shows them, ahead of core's
    /// answer.
    fn change_settings(&mut self) {
        let config = self.settings_widget_state.config();
        self.model.change_settings(SettingsChange {
            relay: config.relay.clone(),
            port: config.port,
            auto_connect: config.auto_connect,
            auto_share: config.auto_share,
        });
    }

    /// Joins the room of the join form, under its username. Core keeps all
    /// three for the next start.
    fn join_room(&mut self) {
        let (username, room, password) = self.settings_widget_state.join();
        self.settings_widget_state.close();
        self.model
            .join_room(username.into(), RoomName::from(room), password);
    }

    /// The videos an action is about: the picked ones, in the window and
    /// in their menu, which the action closes.
    fn videos_acted_on(&mut self, place: Place) -> Vec<Video> {
        match place {
            Place::VideoMenu => {
                self.playlist_widget_state.close_menu();
                self.playlist_widget_state.picked_videos()
            }
            Place::Window => self.playlist_widget_state.picked_videos(),
            Place::Settings | Place::Search(_) | Place::FullName | Place::Help => Vec::new(),
        }
    }

    /// The video to play. One video plays: of several picked ones it is
    /// the one under the cursor, as in the TUI, and their menu, which is
    /// about them all, has none and stays open.
    fn video_played(&mut self, place: Place) -> Option<Video> {
        match place {
            Place::VideoMenu => {
                let only = self.playlist_widget_state.only_picked_video()?;
                self.playlist_widget_state.close_menu();
                Some(only)
            }
            Place::Window => self.playlist_widget_state.picked_video(),
            Place::Settings | Place::Search(_) | Place::FullName | Place::Help => None,
        }
    }

    /// Adds `videos` to the playlist where `client/ui/DESIGN.md` §7 says:
    /// below the picked video, and at the end when none is picked.
    pub fn add_below_picked(&mut self, videos: Vec<Video>) {
        let picked = self.playlist_widget_state.picked();
        self.model.add_videos(videos, picked);
    }

    /// Asks core for `folders` as the library folders, and shows them.
    pub fn change_folders(&mut self, folders: Vec<String>) {
        let paths = folders.iter().map(PathBuf::from).collect();
        self.settings_widget_state.show_folders(folders);
        self.model.change_db_paths(paths);
    }
}
