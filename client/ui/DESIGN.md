# UI design rules

niketsu has three front ends, `iced`, `ratatui` and the screens of the app
(`client/android/ui`), which are the app for Android and the page in a
browser (`client/android/web`), and iOS's later. They are one product. This file is the standard they are
held to, and all of them meet it. Where the code and this file disagree, the
code is wrong.

What is said here of both front ends is of the two on a desktop. It holds for
the app as well, but for what a phone has not: keys, a pointer, a cursor. What
is the app's own is in §7.

The philosophy is the "motivated move": every colour, border, label and badge
exists to tell the user where they are, what state the room is in, or what they
can do next. Anything else is cut.
Source: <https://gist.github.com/birep/bb865b2799d3f86d55fde62d7911afbb>

## 1. The one rule

**Anything a user can perceive that is not pixels or terminal cells is decided
once, in `niketsu-core`.** Words, what an action does, where an added video
lands, what gets saved, how a chat line reads, what counts as an error.

A front end decides only how to draw it and which input triggers it.

If you are about to write a user-visible string, a colour choice, or a playlist
edit inside `client/ui/*`, stop: it belongs in core, or it already exists there.

## 2. Hard rules

Each of these is checked by the compiler, by clippy, by a test, or by review.

1. **Words come from core.** Labels, descriptions, status text and chat lines
   are produced by `niketsu_core::ui` (`Action::label`, the view models in
   `present`, the label and the placeholder of a `TextField`, the program's
   own name in `NAME`). No word in a UI crate is shown to the user, except
   the names of keys and of what the mouse does in the TUI keymap and of
   commands of its command line (`command::name`), the names of keys and of
   what the mouse does in iced's table of shortcuts, and the names of the
   TUI's own themes. What joins two of core's words or stands around a number, a
   space, a comma, a colon, brackets, is drawing.
2. **Every action is an `Action`.** A UI binds an `Action` to a key or a
   control; it never invents an action of its own. Both UIs match on `Action`
   exhaustively, so adding one does not compile until both have answered.
   A text field is a control: the TUI's keymap lists its action without a
   key.
3. **Behaviour comes from core.** Playlist edits, joining, settings and
   sharing go through `UiModel` commands. A UI does not edit a `Playlist` or a
   `Config` value itself, and only reads what core shows (`UiState`): core
   shows what the user did, also before the room has taken it.
4. **Core saves, implicitly.** There is no "save" action. A committed change is
   applied and written by core in the same step. A UI never writes
   `config.toml`. See §6.
5. **Colour has one meaning.** UIs style by `Tone` (§5), never by a literal
   colour. Colour is never the only signal: it is paired with text or a glyph.
6. **Sizes come from tokens.** In iced, spacing, text size, border and radius
   come from its token set (§7), and no view holds a numeric literal. The
   TUI counts in cells and has two things to size: its overlays, by the
   constants of `widget/size.rs` (§7), and its panes, in the one function
   that splits the screen (`Panes::of`).
7. **State is not a button label.** A control that performs an action is named
   by its verb. State is shown as a toggle, a marker or text.
8. **Badges are for the exception.** The normal state shows nothing. "Not in a
   room", "Scanning", "Sharing", "not in your library" are shown; "not
   sharing", "client", "connected" are not.
9. **Every action is discoverable on screen.** TUI: footer and help, both
   generated from the keymap. iced: a visible control; a shortcut is extra,
   and its help, generated from its table of shortcuts, says every action
   and what triggers it besides its control.
10. **One source for key bindings.** The TUI keymap table
    (`client/ui/ratatui/src/keymap.rs`) drives dispatch, footer, help and
    menu. iced's table of shortcuts (`client/ui/iced/src/shortcuts.rs`)
    drives the dispatch of its keys and its help. Nobody writes a key name
    anywhere else.

## 3. The core set

A capability is *what* the user can do. Every UI offers every capability in the
core set, with the same words and the same result. *How* it is triggered
(mouse, keys, drag, command line) is the UI's own business.

| Capability | iced | ratatui | Android | Page |
|---|---|---|---|---|
| Join a room (username, room, password); asked for on start unless joining automatically | yes | yes | yes | yes |
| See whether you are in a room, and which | yes | yes | yes | yes |
| Settings: relay, port, join on start, keep sharing | yes | yes | yes | no keep sharing |
| Library folders: add, remove; the folders a typed path goes on to, filled in by Tab; browse for one | yes | yes | yes | yes |
| Library: file count, scan progress, rescan, stop | yes | yes | yes | count and progress; no rescan, no stop |
| Search the library, matches marked | yes | yes | yes | yes |
| Add from search: several at once | yes | yes | yes | yes |
| Chat: read, scroll, send | yes | yes | yes | yes |
| Users: name, ready or not, which one is you, who hosts, how many | yes | yes | yes | yes |
| Set yourself ready / not ready | yes | yes | yes | yes |
| Playlist: play, remove, reorder | yes | yes | yes | yes |
| Playlist: which video plays, which are not in your library | yes | yes | yes | yes |
| Playlist: add by pasting a name or URL | yes | yes | yes | yes |
| Playlist: select several, act on all | yes | yes | yes | yes |
| Playlist: search and go to a found video, jump to the playing video | yes | yes | yes | yes |
| Playlist: undo and redo its changes, for the whole room | yes | yes | yes | yes |
| Share the playing video, stop sharing | yes | yes | yes | no |
| See who shares the playing video; stream it from them | yes | yes | yes | who shares; no stream |
| Recently added videos | yes | yes | yes | yes |
| Saved playlists: browse, load | yes | yes | yes | yes |
| A name a list cuts: show it in full | yes | yes | yes | yes |
| Choose a theme | yes | yes | yes | yes |
| Help: every action and how to trigger it, filtered by what is typed | yes | yes | yes | yes |

Not in the core set, and free to exist in one UI only: drag and drop, dropping
files from the desktop, resizing panes, the context menu (iced); the command
line, yank/paste registers, reversing a selection, copying a name (ratatui).
These still use core's words and commands.

Two rows mean something else on a phone and in a page: a folder is picked in
the system's picker or the browser's dialog, not typed, and every action is a
control, so that its help has no keys to list.

A capability enters the core set by adding a row here. A row that is "no"
for one UI is a known gap to be closed, not a licence.

A platform that cannot do a capability does not offer it: a page in a
browser cannot share a video, for one. It names the actions it cannot do
once, as niketsu is built for it, and core holds them where every front end
reads them (`UiState::offered`). Core does nothing such an action asks for,
says there is nothing to share or to stream (`can_share_video`,
`can_stream_from_user`), and the help of the bindings leaves them out. The
table records such a capability as "no" for that platform, a gap like any
other. The page's (`client/android/web`): it shares no video and streams
none from another user, so that "Keep sharing" is not among its settings; it
does not scan its folders again and stops no scan, as a folder picked in a
browser is what the browser handed over then.

## 4. Vocabulary

One word per thing. The left column is the only word the user ever reads.

| Say | Never say | Is |
|---|---|---|
| Room | server, session | what you join |
| Join room | login, connect | entering a room |
| Not in a room | disconnected, offline | no room joined |
| Joining room lounge | connecting | a room asked for, until it is there or is known not to be; every front end says it at once |
| host | server, authority | the user whose clock the room follows; shown on their row only |
| Library | database, db, file database, files | the videos found in your folders |
| Library folders | media dirs, media paths, directories, path | where the library is scanned from |
| Rescan library / Stop scan | update, load, start/stop db update | scanning |
| Search library | file search, browser search, database search | fuzzy search over the library |
| Playlist, video | file, entry, filetable | the room's list and its items |
| Play, Remove, Add to playlist | select, delete, push, insert | playlist actions |
| Ready / Not ready | — | a user's state |
| Share this video / Stop sharing | provide, toggle file share | offering your copy to the room |
| Stream from another user | request, file request | watching a copy someone shares |
| not in your library | unavailable, missing | a playlist video you have no file for |
| Join on start | auto connect, auto login | config `auto_connect` |
| Keep sharing | auto share | config `auto_share`: sharing goes on when the room plays another video |
| Settings | options, configuration | relay, port, the two switches, theme, library folders |

The TUI's `space` menu is called **Menu**. The window's list of searches is
called **Search** (`ui::SEARCHES`).

An action that opens something is named by a verb, and what it opened by a
noun (`Action::title`): **Choose library folders** opens the **Library
folders**, **Show recently added** the **Recently added videos**, **Open saved
playlist** the **Saved playlists**. Every other action's title is its label.

## 5. Tone

`Tone` is the meaning; each UI maps it to its theme once.

| Tone | Means | Used for |
|---|---|---|
| `Normal` | nothing special | chat messages, list rows |
| `Muted` | context, not content | timestamps, activity lines ("max paused playback"), log lines, placeholders |
| `Accent` | where you are | focus, cursor, the playing video (with `▶`); in the window, the ground of a picked row |
| `Good` | as it should be | Ready; an active share |
| `Warning` | needs attention soon | Not ready; a video that is not in your library (with `!`) and how many there are; "Not in a room"; warnings |
| `Error` | it did not work | failed actions; a destructive control |

- A chat line is `time`, optional `author`, `text`, `Tone`. No source header
  ("Internal notification", "Room notification") is ever shown. The user's
  own name is bold.
- A fuzzy match is marked by **underline**, not colour, in both UIs.
- Markers: `▶` playing and `!` a video that is not in your library (both
  UIs), which keeps its `Warning` under a cursor and on a picked row. `>`
  cursor (TUI only). No two share a glyph, nor the `…` a cut name ends in.

## 6. Saving

- **Committed means saved.** A toggle or a pick is committed when changed. A
  text field is committed with Enter or when its form is confirmed; Esc
  discards the edit.
- Joining a room commits username, room and password.
- Core applies the change, writes `config.toml`, and reports a failure as an
  `Error` chat line. Changing relay or port rejoins. The room password goes
  to the system's keyring, and into `config.toml` only where there is none:
  that is not a failure, and the chat says nothing of it.
- Each UI keeps only what is its own (theme, pane split) in its own file, and
  writes it when it changes.
- The themes of the window and of the phone are one list, core's
  (`niketsu_core::ui::Theme`): a name and a colour for each tone. What they
  draw with it is theirs. The TUI has its own, made for a terminal.
- There is no "Apply", no "Save", no "& Save". "Restore defaults" is an action
  like any other: core sets relay, port and the two switches back, each UI
  its theme. Library folders and what was typed to join a room stay.
- A name the room gives a user because theirs is taken is shown, not saved:
  the config keeps the name they chose.

## 7. Layout

**The program's name (`NAME`) is at the top left of the main screen of every
front end**: in the window before its buttons, in the TUI on a row of its
own.

**Added videos land after the selected playlist entry, in the order given;
with nothing selected, at the end.** This holds for search, paste, file drop
and saved playlists. Only a drag puts a video where it is dropped.

**The library holds what mpv plays, video and audio**: the files of the
library folders whose names end as mpv's own lists of them say, in any
case, and in a few endings those leave out
(`niketsu_core::file_database::is_playable`). Subtitles, pictures and the
rest are not listed, and nothing says so. **What is pasted is added when it
is a URL or such a name** (`Video::named`), without the spaces around it,
and a file dropped on the window when its name is one (`Video::of_file`);
anything else adds nothing and says nothing. What others add to the
playlist is not judged.

**A search that has added what it found has done its part and closes**:
the search of the library and the saved playlists, in both front ends.
The recently added videos stay, to add more of them. **A search opens anew**,
in both front ends: nothing typed, the cursor on its first row; only the
time span of the recently added videos stays as it was picked. The saved
playlists are read again as their list opens, so one saved in this run is
among them.

**A selection is a cursor and the rows next to it that were taken in as
well**: in both front ends the one value `niketsu_core::ui::Selection`. Its
rows lie together. A cursor that moves leaves the selection, and what is
selected then is the row under it alone. **Extend selection down** takes in
the row below its last and **Extend selection up** the row above its first,
whichever was taken in before, and the cursor is at the other end then:
neither makes a selection smaller. What is done to a video is done to every
video of a selection: they are removed, moved or added together, in their
order. One video plays: of several, the one under the cursor. An added video
lands below the cursor.

**A field that takes a library folder offers the folders that the path
typed may go on to** (`niketsu_core::ui::fitting_folders`), in both front
ends and on the TUI's command line: of the folder the path names, the
folders whose names fit what follows its last separator, found as the
searches find, in any case; those whose names start with it come first,
in the order of their names. A `~` the path starts with is the home folder,
written out in what is offered, so that the folder added is one the library
can be scanned from. A folder whose name starts with a dot is offered once a
dot is typed. Nothing typed fits nothing; where nothing fits, nothing is
listed and nothing says so: what is typed may be the folder itself. The
file system is read away from the front end, so that a share that does not
answer holds up nothing. Filling one in does not look again: the list
stays until something is typed. What is added for what was typed is
decided once (`niketsu_core::ui::folder_to_add`): the path without the
spaces around it and a separator at its end, its `~` written out;
nothing for an empty line or a folder that is there already.
**Browse** picks a folder without typing it: the window opens the
system's dialog for a folder, and the TUI browses the folders it lists
under the field, from the folder typed, or from the home folder while
nothing is (`niketsu_core::ui::browse_from`), into a folder (`inside`)
and out of it (`above`). Nothing of it asks the disk more than the list
does. The folder picked is added as a typed one is.

**A name too long for its row is cut, the same way in every list of both
front ends**: the start of it that fits, without spaces at its end, a
little room, `…` (`ui::CUT_NAME_END`), and a little room before the end of
the row or what follows on it. In the TUI that room is a space and a free
cell, so that the gap is one cell and never two; in iced `gap::XS` on
either side, measured by `widget/cut.rs`, as iced 0.14 cannot end a text
in an ellipsis. A name that fits is whole, and what a search matched stays
underlined. A row of a list is one line: the playlist, the searches, the
recently added videos, the saved playlists and their videos, the library
folders and the folders that fit (TUI), and what the command line offers.
The chat wraps its lines. **Show full name** shows the whole name of the
row under the cursor of such a list, wrapped, on the list, which is as it
was when it is left; it is left by Back and by the key that shows it.

**How long a list is, is core's to say, and it is one number: 1,000**
(`ui::LISTED_AT_MOST`). It holds for every list core makes for a front end
to show:

| List | Its first 1,000 are |
|---|---|
| Search library | the videos that match best; with nothing typed, the first of the library |
| Search playlist | the videos that match best; with nothing typed, the first of the playlist |
| Saved playlists | the playlists that match best |
| Recently added videos | the newest of the picked time span, a month until another is picked |
| Folders that fit a path | the folders whose names start with what is typed, then those that fit best |

The playlist itself, the users and the chat are not such lists and are
shown whole. A front end shows all it is given and cuts nothing off
itself, so both show the same; where it counts, it counts what it shows. A
list that core cut off says so in core's words (`cut_off_note`, "Only the
first 1,000 results are shown"), `Muted`, between the field or the heading
and the list: in iced as a line above the list, in the TUI at the left end
of the line that counts it. A list that was not cut off says nothing.
A list that is empty says so in core's words (`nothing_listed`, "Nothing
found", "Nothing was added in this time span"), `Muted`, where its rows
would be: in the TUI in its first row, in iced below the field. A search
says it once it has answered, not while it looks.

### iced

- Spacing: `XS 2`, `S 5`, `M 10`, `L 20`. Text: `BODY 14`, `HEADING 18`,
  `TITLE 24`. Border `1`, radius `5`. The window behind a modal: `DIM 0.5`
  of its ground laid over it. Widths that are not left to the
  content: `LABEL 150` for the labels of a form, `MENU 250` for the menu of
  a playlist video, `FORM 600` for a modal with a form and for a name
  shown in full, at most.
- All of these, the colour of a tone, the button roles and the frames are in
  `styling.rs`, and nowhere else. A tone is a colour of the theme's palette,
  moved away from the ground it stands on until it reads as text: by a
  contrast of 3:1, as WCAG asks of large text and the parts of an
  interface, so that a theme keeps its own colour wherever it reads that
  well. Plain text that is moved is held to 4.5:1. `Muted` is the text
  colour, fainter.
- Borders frame the panes of the main window and the modal surface. Nothing
  bordered sits inside something bordered; inside a pane, space and headings
  separate. The library is one row above the panes and has no frame.
- A modal lies on the window: it stands on the theme's faintest ground,
  its tones read on that, and the window behind it is dimmed by its own
  ground laid over it at `DIM`.
- A pane says above its content what it is, how many rows it holds, and on
  the right what is not the normal state: the room on the users; on the
  playlist how many of its videos are not in your library ("3 not in your
  library") and "Sharing", in that order. It says it on a band of the
  theme's faintest ground, in the tones of a modal, which read on that
  ground.
- Buttons: `primary` for the one main action of a view, at most one; `plain`
  for the rest; `destructive` for removal only. A button's colour never shows
  state.
- A label is text, not a disabled button. Ready is a switch, `Good` while
  it is on, as "Ready" is in the users; every other switch that is on is
  the accent's. Sharing and
  streaming are buttons named by what they do, each disabled unless core
  says there is something to share (`can_share_video`) or to stream
  (`can_stream_from_user`); sharing can always be stopped.
- The picked rows of a list stand on the accent's ground, its weak form,
  and keep their tones, which read on it. A row under the pointer stands
  on the faintest ground of the theme, as one that can be clicked. A
  click picks a row; with Shift held it picks the rows from the
  picked one to it. A press on one of several picked videos leaves them
  picked while it lasts, so that a drag moves them all; let go of without a
  drag, it picks that video alone.
- Picked videos stay picked wherever the playlist moves them, as long as
  they lie together. Where they no longer do, or one of them is gone, only
  the video under the cursor stays picked: nothing is done to a video the
  user did not pick.
- A playlist row is `▶` if it plays, the name, and at the end of the row
  `!` for a video that is not in your library, whose name is `Warning`
  then, but the playing video's, which stays `Accent`. The words are said
  once, beside the heading. A name too long for the row is cut (§7) so
  that the `!` is read, which follows its box at the row's `gap::S`: the
  `…` never touches it.
- The menu of a playlist video is the menu of the picked videos: a right
  click on a video that is none of them picks it first. It says what it is
  about, one video by its name and several by their number, and offers to
  play only one.
- After the name are "Settings", the list "Search" and "Help". The list
  holds what opens a search or finds a video: "Search library", "Search
  playlist", "Go to playing video" while a video of the playlist plays,
  "Show recently added" and "Open saved playlist", each with its key.
- Above the videos of the playlist are the two buttons that step along its
  changes, "Undo" and "Redo", disabled unless core says there is a change
  to step to. When the room starts playing another video the playlist
  scrolls to it, and leaves its cursor where it was; told of the same video
  again, it stays where the user had it.
- A hover over a control says the keys that trigger its action where it
  stands, written from the table of shortcuts, and nothing else; also
  while the control is disabled, and nothing for a control without keys.
  It shows above the control, below it on the top row of the window. A
  button is made in `widget/control.rs` alone (`clippy.toml` bans the
  others): a labelled one is its action's, with that hover; a list row is
  `control::row`. A test holds that no control of the main window is
  without a key.
- A search is one modal, for the library and for the playlist: the field,
  one primary button, and the found videos with what the search matched
  underlined. The button says what the search is for: "Add to playlist"
  for the found videos that are selected, "Go to video" for the one under
  the cursor; either closes the search. Enter and a second click on a
  found video do the same. The search of the playlist selects one video. A search
  looks again through what it searches when that changes, the library or
  the playlist, as the TUI's do.
- The recently added videos are that modal too, opened from the list of
  searches. In place of the field it says what it shows and how
  many, like the heading of a pane, and at the right has the time spans to
  pick from; its button is "Add to playlist", which leaves it open. They
  are those of the library as it is while they are shown.
- The saved playlists are that modal as well, opened from the list of
  searches. A found row is a playlist, by its room and when it was
  saved, and beside the list stand the videos of the one under the cursor
  and how many they are. One playlist is selected; "Add to playlist" adds
  its videos and closes the modal.
- A name shown in full is a modal on what was open, a search or the
  window: "Show full name" as its heading, Back, and the name, wrapped.
  The field of a search beneath it gets the keyboard back as it is left.
- The help is a modal, opened by the button "Help". The parts of the
  window are its tabs, down its left side, and the one picked lists each
  action offered there: its label, what it does, and at the end of the row
  what triggers it besides its control. It opens on the part it showed
  last, with the keyboard in its filter: what is typed shows the actions of
  every part that fit it, under the title of their part, as core decides it
  (`ui::help_fits`); a tab shows its part whole again.
- A list scrolls to the row a key moved its cursor to or took into the
  selection: just far enough to show the row in full, and not at all when
  it shows already. "Go to playing video" and "Go to video" put the row
  they go to in the middle, as far as the list goes, wherever it was.
- A chat line is its time, who wrote it, and what was said; a line too long
  for the pane goes on below what was said, not below the time.
- The settings are one modal: the join form, whose button "Join room" is
  the one primary button, then what niketsu keeps, in the order of the
  TUI's settings, then the library folders, each with its button to remove
  it and below them a field to add one, with "Add folder" and "Browse"
  beside it. Restore defaults and Back are at its top. Nothing in it asks
  to be saved.
- "Browse" opens the system's dialog for a folder, titled "Add folder",
  and is disabled while it is open. A dialog closed without a pick, or
  one that could not be opened, adds nothing and says nothing.
- Below the field of the folders are the folders what is typed may go on
  to, as rows of a list; the one filled in last is picked. Tab in the field
  fills in the next of them, and a click on one fills it in.
- A switch and the theme take effect as they change. The relay and the
  port are typed, and Enter in either field, or "Confirm" beside them,
  takes over both, unless the port is not a port; the modal stays open.
  "Confirm" is enabled while something typed waits. Back and Esc drop
  what was typed and not taken over.
- A control sends its `Action`. Keys are extra, and each is a row of the
  table of shortcuts, which the help and the hovers are written from. Every
  button of the main window has a key held with Ctrl (Cmd on macOS), or a
  function key, so that it holds while a field has the keyboard: F1 the
  help, Ctrl+P the settings, Ctrl+F, Ctrl+Shift+F, Ctrl+G, Ctrl+R and
  Ctrl+O what the list of searches holds, F5 rescans and stops a scan,
  Ctrl+Space sets ready (on macOS, where Cmd with Space is the system's,
  Ready has Space alone, and a field types a space: the switch is its
  control then), Ctrl+Shift+S shares and stops sharing, whichever its button shows,
  Ctrl+Shift+X streams. No key of the window writes a character, as Ctrl
  with a comma does, which a field would type. A key is what is held and
  what is pressed (`shortcuts::Key`): its name is written from that, and a
  press is matched by it, so no name differs from the key that works. Esc leaves a modal,
  Space sets ready, Up and Down move the cursor of the playlist and of a
  search, Enter does what the button of a search does, Shift with Down
  or Up takes the row below or above into the selection, of the playlist, of
  the library's search and of the recently added videos, Del removes the picked videos,
  Ctrl+V adds from the clipboard, Ctrl+Z and Ctrl+Shift+Z undo and
  redo a change of the playlist, and Ctrl+I shows the name under the
  cursor of the playlist or of a search in full, and leaves it again. A key that a field took is the
  field's, but Esc; Up and Down, Ctrl+Z and Ctrl+Shift+Z are the
  playlist's only while no field has the keyboard. Tab fills in a folder,
  in the field of the folders alone. The table also says what the mouse does to a row, a double
  click, a click with Shift held, a drag, which the row itself answers.

### Android

- Colours, the tones among them, and sizes are in `Theme.kt`, and nowhere
  else. What is not ours is Material's: its type, its spacing inside a
  control. The theme is one of core's, or "Same as the system"
  (`Theme::SAME_AS_SYSTEM`), Light or Dark as the phone is set, which is what
  Restore defaults sets it back to; every colour is moved until it reads on
  every ground. What stands on a picture has Dark's colours in every theme.
- The screens (`client/android/ui`) know nothing of Android: they are handed
  what they show and the words, and what they can ask for. Turning the screen,
  hiding the system's bars and taking the whole screen is asked of a
  `Display`.
- **The screens are one for Android, the page and iOS.** The layout is theirs
  alone: a platform draws nothing but the picture of the video
  (`Player.Picture`), no size, colour, word, screen or control of its own.
  Where a platform needs them to differ, core says so (what it does not
  offer, §3) or the shared screens change, for every platform; no `if` on the
  platform in them and no `expect`/`actual` for a look. What is the browser's
  own stays outside them: the name while the page loads, its file dialog,
  and the fonts it has to fetch to draw what a phone draws, for Japanese,
  for emoji and for what is bold.
- In a page a mouse is a finger: a click is a touch, a held click holds, the
  wheel scrolls. What a finger finds by holding, a mouse finds where it
  points: over a video of the playlist the grip shows. A narrow window is laid out as a phone, one as wide as a
  screen as a tablet held sideways.
- **What is done to a thing stands on that thing**: to the video on its
  picture, to the playlist above it, to a video on its row. The three dots at
  the top right hold only what changes nothing of these, a page for each
  topic, and each entry says how it is now.
- **A control that stands in a bar answers a touch on itself, and shows it
  in its own shape**: a glyph in its circle, a switch on itself, a button on
  its ground, and what is done to picked videos on the rounded ground of its
  glyph and name, spread over the bar as they are. The word before a switch
  in a bar, as Ready's, answers no touch, and is said once, by the switch,
  to who does not see it. **A row of a list answers as a whole**: a video, a
  found video, a choice among the options or the themes, an entry of the
  menu, and a switch among such rows, as "Share this video" and those of the
  settings.
- **What shows only a glyph says its name to a pointer that rests on it**
  (`Named`, `Hints.kt`): the name it has for who does not see it, and
  nothing more, below the control or above it where there is no room, after
  half a second, and gone with a press. Every button that is a glyph has it,
  the glyphs of the room's bar and the grip of a video; what has its word
  beside it has none (§8). It is drawn in the picture of the screens, not in
  a window over them, which would take the click from its control, and is
  told to nobody who does not see it: the control says the same. A finger
  rests on nothing, so a phone shows none.
- **Upright, below the video lie the video's row, the room's bar and one
  thing more: the chat, the playlist or the users.** The video's row has the
  name of the playing video, and at its end the Playback button, while a
  video plays, and the switch Ready; it is there whether a video plays or
  not. The room's bar has the room's name with "Sharing" beside it, below it
  who the room waits for (`ui::waiting_note`) or why there is no room
  (`UiState::room_failure`), and at its end three glyphs that choose what
  lies below the bar, each named for who does not see it (`Pane::title`);
  the chosen one is marked. It is the chat until another is chosen, and
  again after going back. **The room's bar stands over what tells of the
  room**, on a narrow screen and on a wide one. Its words answer no touch:
  the glyph beside them shows the users. In no room "Join room" stands
  before the glyphs, plain text, and opens the form.
- The picture is as wide as the phone. With a keyboard the two rows go, and
  the picture shrinks only as far as the chat needs (`LeastChat`).
- A touch on the picture shows its controls, another hides them, and while
  the video plays they go by themselves, on a full screen while it is paused
  as well. The speed is said only where it is
  not the normal one.
- The options of the playback are in two parts, what is "For the whole room"
  and what is "Only for you", the tracks, which are not there where the
  player tells of none, as a page's does not. Whether they are open is apart
  from what the room's bar chose. Their button is in the video's row, before
  Ready, while a video plays: it opens them and closes them again. Upright
  they lie in the place of what the room's bar chose, which no glyph marks
  meanwhile, and closing them shows it again. A glyph that is touched closes
  them, and Back does, before it goes back to the chat. Where the video is
  alone the button is on the picture, and they lie beside it.
- **Full screen is the video alone.** A phone held sideways shows that, and
  the button turns the screen for it. A window that is too low for more (a
  phone held sideways, a short browser window, an app beside another) shows
  it as well, and its controls hold the Menu button; Leave full screen is
  only where the user filled the screen, as a low window stays low. It is at
  the bottom right of the picture, where Full screen was. What is the room's
  stands at the top there: the name of the video and who the room waits for
  at the left, Ready and the Playback button at the right. Over the video stands, for a few
  seconds and at most three at once, what another user did to the playback,
  and longer what went wrong (`ChatLine::over_video`); that the room is lost
  stays until there is one again. The chat does not show there. What stands at
  the edges keeps clear of the round corners of a phone (`clearOfCorners`).
- The picture is at one place of the composition, whatever lies around it:
  moved to another, it would get a new surface, and the video hang for it.
- In no room and with no video playing, the form to join one is the screen,
  below why a room was lost or could not be joined (`UiState::room_failure`).
  While one is joined the form says so and its button turns, and the form can
  be sent again. Below it are the settings, where the relay is.
- A touch on a video of the playlist plays it. Holding one picks it, and
  while one is picked a touch picks another or leaves it, wherever it lies:
  a finger has no Shift, so this is no `Selection`. The picked ones are
  removed, or dragged by the grip at the end of their rows. The finger that
  holds a video drags it at once, and a single one is picked no more where it
  is dropped. While a pointer is over a video its grip shows, muted, before
  it is picked: a click on it picks the video, as holding does, and pressing
  it and moving drags the video at once. The grip says "Move" to who does not
  see it. A finger is over nothing, so a phone shows no grip before a video
  is held.
- The search above the playlist lists what it finds in the playlist's place.
  A touch on a found video goes back to the playlist, to that video, which is
  picked there. Scrolled away from the playing video, the list has a button
  that goes back to it, but not while a video is picked: it would lie on a grip.
- The `+` above the playlist opens the page to add videos: what the search of
  the library finds, and while nothing is typed the recently added videos,
  with their time spans, above all of the library; and what the clipboard
  holds. The saved playlists open from there: a touch on one shows its
  videos, which are added together. A touch picks a video, which stays picked while another is searched
  for, and holding one shows its name in full. The picked ones are added in
  the order they were picked, below the playing video, which stands in for the
  selected one here, or at the end while there is none, and the page goes back
  to the playlist. A clipboard that names no video says so there
  (`LineError::NotAVideo`). While the library has no folders there is nothing
  to search: in place of the search and the recently added videos the page
  says so (`LibraryStatus::NO_FOLDERS`) and has "Add folder" below it, which
  is the one of the library folders; the clipboard and the saved playlists
  stay.
- The library folders are a page of the menu, which says how many videos there
  are or how far the scan is. A folder shows its name and, where the system
  knows it, the folder it lies in; its URI is never shown. It is a card with a
  glyph, and what can be done on the page is plain text beside it.
- Themes, settings and help are pages of the menu as well. A theme shows its
  tones on its ground beside its name, and a touch is the choice. The relay
  and its port are taken over by Confirm; going back drops what was typed.
- "Share this video" is a switch among what is "For the whole room" of the
  playback, and "Sharing" stands beside the name of the room.
- "Stream from another user" stands on the empty picture, and only while core
  says there is something to stream and the player has nothing loaded.
- **A wide screen has the playlist below the video, always**, and beside it
  a column that the room's bar heads: its glyphs are two, the chat and the
  users, and the column shows the one chosen. The users never lie below the
  video there. The options of the playback lie in the playlist's place, and
  leave the column alone. A window that grows wide or narrow keeps the
  choice: the users are the users in either, and the playlist chosen narrow
  is the chat in the column, and the playlist again once it is narrow.
- **Who does not see the video does not play it.** A video that plays goes on
  in a small window when niketsu is left. Once that is closed, or the phone is
  locked, the user has paused. Where nothing plays they are not ready from then
  on, so that the room does not start without them. They say so again
  themselves when they are back. Picking a library folder is not leaving.
- **They stay in the room**, as with a window that lies behind others. A
  notification says in which, with the playing video and "Pause" or "Play", and
  "Quit". That, or swiping niketsu away among the recent apps, is what closing
  the window is on a desktop.
- The small window is the picture alone: its controls are the system's.
- Another app that takes the sound, a call among them, and headphones that are
  pulled out pause as the user does. Nothing goes on by itself afterwards.
- The player's controls show a glyph, and core names them
  (`PlayerControl`) for who does not see it. The mark of the playing video is
  drawn as well: a phone's font makes a coloured picture of `▶`.
- Rows of a list are 32 high with text of 14, less than Material's 48: they
  lie together. A line to type into is 40, and a button that shows a glyph
  44.
- In a page, Esc and the browser's Back go back where a phone's back does,
  and the browser leaving its full screen leaves the video's. The browser is
  asked for its full screen only where the user filled the screen
  (`Display.fill`): a window that is low stays a window.

### ratatui

- `Theme` carries the tones. No `Color::` and no `.green()`-style shortcut
  outside `theme.rs`.
- Panes are bordered. Focus is an `Accent` border; an entered pane also has a
  bold title. An overlay has one border, drawn like that of an entered pane;
  its sections are split by a rule.
- An overlay is sized by one rule, and every number of it is a constant of
  `widget/size.rs`. A side is as long as its content where that is known,
  and a share of the screen within bounds where it is not: `NARROW` (half,
  60 to 90 columns) for a form, the library folders and the help, `WIDE`
  (four fifths, 76 to 160) where something is searched and for the
  recently added videos; `SHORT` (half, 14 to 24 rows) for the library
  folders and the help, `TALL` (four fifths, 20 to 48) where something is
  searched and for the recently added videos. No overlay is larger than the
  screen, and none covers the footer, which says its keys. All lie in the
  middle but the menu, which is at the lower right, and what the command
  line offers, at the lower left above it.
- In the library folders the folders what is typed may go on to are listed
  under the field, below a rule that counts them, in at most half of the
  rows below the field; the library folders keep the rest. Tab fills in the
  next of them and Shift+Tab the one before, as on the command line. The
  help says so and the footer does not, as a shell does not: at 80 columns
  it has room for the keys that are the overlay's own up to "Esc: Back".
- Ctrl+B in the library folders, and `browse` on the command line, browse
  for a folder: a mode of the overlay, in which the list under the field
  has the keyboard. As in a file manager, the field holds the folder whose
  folders are listed, and the cursor lands on the first of them; a folder
  with none lists no row. Up and Down move the cursor, Right goes into the
  folder under it and Left out of the one listed, the cursor on the folder
  just left, as a file manager has the folder above to the left. Enter
  adds the folder under the cursor, or with none the one listed. Esc goes
  back to typing, the field holding the folder listed and no row under the
  cursor, and so does any other key, which then does what it does there.
- The recently added videos are an overlay, as they are a modal in the
  window: opened from the menu and by `recent` on the command line, and
  on a time span typed there (`span past week`). Left and Right step
  through the time spans, `x` and `X` take the row below or above into the
  selection, and Enter adds the selected videos below the cursor of the playlist and
  leaves the overlay open, to add more of them.
- A form is a row for each field, its label and then its value, with a free
  row between two fields and free cells around them all. No field has a
  frame of its own. On a terminal too short for that, the free rows go
  before a field does: first those between the fields, then the others.
- The help is the same size on every tab. A name shown in full is as wide
  as the name, and wrapped where the screen is not.
- The row under a cursor has `>` in front, in a list and in a form. In a
  list it is `Accent` and bold, on a ground of its own that is not the
  background in any theme, and so are the rows of a selection. Where a
  list has the keyboard beside another list, as while a folder is browsed
  for beside the library folders, the other keeps its cursor on that
  ground in the `Normal` tone, not bold, so that the one that moves is
  plain. The chat
  and the users show their cursor only while entered, so the newest chat
  line keeps its tone. A list that has rows has a cursor: a pane that is
  entered is entered on a row, and the first key moves from it.
- Tab goes round the screen through every pane, the field a message is
  written in after the chat, and Shift+Tab the other way. Between the
  panes it moves the focus; inside one it goes into the next.
- An overlay is left by Esc. The menu, the help and a name shown in full
  are also left by the key that opened them, and a key they do not bind
  does nothing there.
- The mouse does nothing that no key does. A click enters the pane it is
  on and puts the cursor on the row under it, or on the field of a form,
  where it turns a switch as well; one on an entry of the menu does it, and
  one on a folder that fits fills it in. A double click does what it does in the window: it plays the
  video, adds what is under it, or goes to the video found; while a folder
  is browsed for it goes into the folder. A second click counts while it is
  soon after the first (`ui::DOUBLE_CLICK`, for both front ends) and on the
  same name: the list may have changed. A click beside an overlay is Back
  and does nothing to what is beneath, as beside a modal of the window; on
  the footer it does nothing.
- A right click opens the menu in the pane under it, with the cursor on the
  row: in every pane, also where a message is typed and Space is a letter.
  A row that is selected stays so, with the others, as in the window.
- A click on the line of the help that names its tab turns to the next one,
  and on the left half of it to the one before.
- The wheel moves the cursor of the list under the pointer by a row, and the
  list follows; it stops at the first and the last row, where Up and Down
  go round. It enters no pane, so that the chat can be read while a
  message is written. Where the cursor does not show, in the chat and the
  users that are not entered, it goes on from the edge of what shows: every
  turn scrolls.
- The terminal is asked for clicks and the wheel, not for the moves of the
  pointer, and gets its mouse back when niketsu ends. Meanwhile it selects
  text with Shift held, which the frame of the help says.
- A name a list cuts (§7) is shown in full, for the row under the cursor,
  in an overlay that lies on the list: by `f` where a letter is not typed
  (the playlist, the recently added videos), by Ctrl+F where it is (the
  searches, the saved playlists, the library folders and the folder browsed
  to). Leaving it leads back to the list as it was.
- Extend selection down is `x`, and Ctrl+X where a letter is typed; Extend
  selection up is `X`, and Shift+Up where a letter is typed, with Shift+Down
  beside Ctrl+X: a terminal tells no Shift from a letter held with Ctrl.
  A click with Ctrl held selects the rows from the one under the cursor to
  it, as one with Shift held does in the window: most terminals keep Shift
  to mark text. Where one passes it on, it does the same.
  Where an arrow held with Shift is bound to nothing, it is the arrow.
- What a frame says besides its title is on its right: the room on the
  users, the time span on the recently added videos, "Sharing" on the
  playlist; a count is at its lower right. How many videos of the playlist
  are not in your library is at its lower left.
- A playlist row is `▶` if it plays, the name, and `!` at the right edge of
  the row for a video that is not in your library, at least a cell from the
  name; its name is `Warning` then, but the playing video's, which stays
  `Accent`. A name too long for the row is cut (§7) so that the `!` is
  read: the cell free after the `…` is the one before the `!`. Under the
  cursor the `!` keeps its `Warning`, on the cursor's ground.
- A list scrolls to the row a key moved its cursor to or took into the
  selection, and to the middle the row it went to, as the window's do, and
  so does its scrollbar, which is drawn only when the content overflows.
- The footer shows the bindings of the current context, from the keymap,
  without what the mouse does, which the help says.
  The help has a tab for every context, lists all of its bindings, and says
  what the action under the cursor does. A tab says a key once: a binding
  of a part of its context (the filter of the help, browsing for a folder)
  whose action a row above has, by the same keys or more, is not listed
  again; the same key for another action is. `/` types into its filter, which
  says so while nothing is typed, and lists the bindings of every tab that
  fit what is typed, each with its tab, as core decides it; Enter keeps
  the filter and Esc drops it, and Up and Down move again once it is
  kept. Its tab of the command line writes each
  command as it is typed, `mv <video> <position>`, where a key stands.
- Keys are written as their name (`Enter`, `Esc`, `Ctrl+D`), once, no glyph.
- An action that steps through choices (theme, time span) has a key to step
  on and one to step back, bound as one action.
- On the command line an action is typed by its name (`command::name`):
  short, one word, lower case, as a shell's command is (`rescan`, `rm`,
  `mv`); nothing else is a command, and neither is a way of moving
  around. What it is done to follows the name: its parameters, which core
  names, orders and marks as optional (`Action::parameters`), each a
  word, and a word with a space in it in double quotes (`join "movie
  night" secret`). The one parameter of an action that is a name, a video
  or a message, takes the words typed beyond the others without quotes
  (`mv Harbour Lights - 01.mkv 3`). A position counts from 1. A command all
  of whose parameters may be left off, and are, does what its key does.
- Above the command line, at its left, is what fits what is typed, found
  as the searches find, in any case. While no command is named it is a
  table of the names that fit, row by row, the best first, each column as
  wide as its widest name. Once one is named, or is the one that fits, or
  is stepped onto, the list says it as it is typed, what it is done to
  written as a function's parameters are, `<required>` and `[optional]`,
  the parameter typed in the bold accent, and below what it does. Under a
  rule follows what fits the parameter typed, by its kind: a video, a
  folder, a theme, a time span, a position with the video at it; nothing
  for what is the user's own, like a message or a room. A name is filled
  in in quotes where another parameter follows it, so that the next word
  typed is that parameter. The folder to add is a path, and what is
  offered for it is what the field of the library folders offers. Tab
  fills in the next of them and Shift+Tab the one before; Up and Down
  bring back the lines typed before, for the run.
- Once a line is confirmed the footer says briefly how it went, in place
  of the keys, as one tile of the prompt and what it says: in the tone
  `Good` with the line, for less than a second; or in `Warning` with why
  it did not run, for two seconds, in core's words (`LineError`): no command of that name, a
  parameter not given, a quote not closed, what it names not there, or a
  video to add that is none (`Video::named`, as for a paste).
  The chat is not told.

## 8. Copy

- Sentence case. Actions are verbs. Status is a plain statement.
- An error is a sentence and ends in a full stop. A status and what a user
  did are statements without one, like a label: "Library scan finished",
  "max paused playback".
  - An error that ends in what is not niketsu's words, a name typed, a path
    or the reason the system gave after a colon, ends in a full stop after
    it all the same: "Your settings could not be saved: disk full."; a name
    typed stands in double quotes before it.
  - An error may be two sentences, each with its full stop, the second
    saying what to do. A status is one statement, however long, and ends in
    none: "The library has no folders yet".
  - Why there is no room, which stands where the room was and in the chat,
    is an error, and so is each reason a connection ends for.
  - Not held to it are the words of others: a log line shown in the chat
    (`--log-level-chat`), what the program prints when it cannot start, the
    words of a library that end a connection before the relay was asked,
    and what peers tell each other, as why a part of a video was not sent,
    which only the log shows.
- The program is `niketsu`, in lower case, in a sentence, in the title of
  its window and as the binary.
- No greeting, no tagline, no exclamation, no emoji.
- No word from the "Never say" column, and none of: client, peer, provider,
  internal, notification, widget, core.
- No hint that repeats its control. A placeholder says what to type
  ("Room name"), not that you may type ("Enter the room").
- An error says what happened and, if the user can act, what to do: "Nobody
  in the room shares this video."
- Values are formatted for people: `12:34`, not `754.123456s`.
- The book's page on using niketsu (`book/src/usage.md`) follows these rules
  and §4, and names a control by the label it has on screen. The rest of
  the book is a joke on machine-written prose, on purpose, and is held to
  none of this but the facts and the spelling of the name.

Tests hold the full stop where the sentences can be listed: every problem
core tells the chat of (`ui::Problem`), every error of the command line
(`LineError`) and every reason a room ends for or is not had for (the
communicator's `Stop`, and why the relay could not be reached, is too old
or refused the room) ends in one, as `ui::ends_as_an_error` says,
and what an empty or a cut off list says and `LibraryStatus::NO_FOLDERS`
end in none. A new error is a variant of one of them, and is held as well.

## 9. Changing the UI

1. A feature is a module. All of it that is not drawing, its state, rules,
   words and tests, is one module of core; each front end has one file
   that draws it and binds its input; gluing it in is rows of the tables
   there are (`Action`, keymap, shortcuts, §3) and one call where it
   opens. The folder browser is the example: core's `ui/folders.rs`, the
   window's `widget/browse.rs`, the TUI's mode of the library folders
   (`widget/media`). A feature that cannot be cut like that says why
   before it is built.
2. Name it. Reuse an `Action`, or add one with a label and a description that
   pass §4 and §8.
3. Put the behaviour in core: a `UiModel` command, its handler, a test next to
   it.
4. If it is a capability, add a row to §3.
5. Answer the `Action` in every UI. A UI that cannot offer it yet returns
   `Unsupported` and the row in §3 says "no".
6. TUI: add the binding to the keymap and answer the action in `perform`.
   Do not touch footer, help or menu. iced: give it a control, answer the
   action in `perform`, and add a row to the table of shortcuts, with what
   else triggers it. Do not touch the help. Android: give it a control of its
   name. The help lists it by itself, unless it is among what a phone has no
   use for (`client/ffi/src/words.rs`).
7. Use tokens and tones. If a new one seems needed, add it here first.
8. Update the screen snapshots and look at the diff.

## 10. Review checklist

| Check | Passes when |
|---|---|
| Motivation | every border, colour and marker shows state or structure |
| Words | no user-visible literal in `client/ui`; every word is in §4 |
| Copy | an error ends in a full stop, a status in none (§8) |
| Parity | the `Action` is answered in every UI; §3 is up to date |
| Exception | the normal state shows no badge |
| Signal | no meaning carried by colour alone |
| Tokens | no literal colour in a view; no numeric literal in a view of iced; no size of a TUI overlay outside `widget/size.rs` |
| Saving | no UI writes `config.toml`; nothing asks the user to save |
| Discoverable | the action shows in the footer/help or as a control |
