# Usage

niketsu plays a video in [mpv](https://mpv.io) for everyone in a room at the
same position. Each user plays their own copy of the video; niketsu keeps the
players together.

## What you need

- [mpv](https://mpv.io/installation/), installed. niketsu loads it as a
  library when it starts and does not bring its own.
- The videos you want to watch, or someone in the room who shares theirs.

## Start

```bash
niketsu
```

niketsu opens its window and a second one of mpv for the video.

<img src="./images/niketsu_iced.png" alt="The window of niketsu in a room with three users" style="max-width: 100%;"/>

To run it in a terminal instead:

```bash
niketsu --ui ratatui
```

<img src="./images/niketsu_ratatui.png" alt="niketsu in a terminal, in the same room" style="max-width: 100%;"/>

Both show the same room in the same words. The window is worked with the
mouse, the terminal with keys, and [with the mouse](#the-mouse-in-the-terminal)
where that is quicker.

## Join a room

When it starts, niketsu asks for a username, a room and a password. **Join
room** enters the room. The first user to join a room opens it with the
password they chose; everyone after them needs that password.

The first user in a room is its host: the room follows their clock, and the
user list marks them `host`. When the host leaves, another user takes over and
the video plays on.

While it is on its way, it says "Joining room" and the name. If the relay cannot
be reached, niketsu names the address it tried and goes on trying by itself:
check **Relay** and **Port** in the settings, and your internet connection.

The relay only introduces the users of a room to each other; everything of
the room goes between them directly, and the relay carries none of it. If no
direct connection to the host comes about, as behind some networks of
companies and phone carriers, niketsu says so after 20 seconds and does not
join. If the relay is older than your niketsu, niketsu says that it needs a
newer version, and does not ask it again until you join anew.

niketsu remembers what you typed. Turn on **Join on start** in the settings to
enter the same room whenever it starts, without being asked.

## Library

Your library is the videos niketsu found in your library folders: the files,
audio too, whose names end in what mpv plays, like `.mkv`, `.mp4` or `.flac`.
Subtitles, pictures and other files are left out. Add a folder
under **Library folders** in the settings (**Choose library folders** in the
terminal's menu, `folders` on its command line); niketsu scans it at once.
**Rescan library** scans again after you have added or moved videos.

While you type a folder, the folders it can go on to are listed below the
field: `~/vid` lists the folders of your home folder whose names fit `vid`,
those that start with it first.
`Tab` fills in the next of them; in the window a click fills one in as well,
and in the terminal `Shift+Tab` fills in the one before. A folder whose name
starts with a dot is listed once you type the dot.

**Browse** picks a folder without typing it. In the window it opens your
system's dialog for a folder. In the terminal it is `Ctrl+B` in the library
folders, or `browse` on the command line: the folders of the one you typed,
or of your home folder, are listed below the field, the cursor on the first.
`Up` and `Down` move through them, `Right` goes into a folder and `Left` out of
it, the cursor back on the folder you left. `Enter` adds the folder under the
cursor, or, in a folder with none in it, that folder. `Esc` goes back to
typing, with the folder you were in in the field.

A video is known by its file name. Two users watch the same video when each
has a file of that name in their library, whatever folder it is in.

## Playlist

The room has one playlist, and every user can change it. In the window the
searches are in the list **Search** at the top: of the library and of the
playlist, the recently added videos, the saved playlists, and the way to the
playing video.

- **Search library** finds a video by a part of its name and adds it to the
  playlist.
- **Show recently added** lists the videos that came into your library in
  the past day, week or month, the newest first, to add them to the playlist.
  Of more than a thousand it lists the newest.
- **Open saved playlist** lists the playlists niketsu saved from your rooms, each
  by its room and when it was saved, with the videos it holds. **Add to playlist**
  adds all videos of the one you chose.
- The name of a video or a URL in the clipboard is added by pasting it; any
  other text is not. A URL is played by mpv directly, so it needs no file.
- **Play** plays a video for the room, **Remove** takes it off the playlist.
- **Search playlist** finds a video of the playlist by a part of its name,
  and **Go to video** moves to it. **Go to playing video** moves to the one
  the room plays. In the window the playlist also scrolls to a video when
  the room starts playing it.
- Several videos are selected to remove, move or add them together: in the
  window by a click with `Shift` held, or with `Shift+Down` and `Shift+Up`; in
  the terminal by **Extend selection down** and **Extend selection up**: `x`
  and `X`, and `Shift+Down` and `Shift+Up` where you type, or by a click with
  `Ctrl` held, which xterm keeps for its own menu.
- **Undo** sets the playlist back to how it was before its last change,
  whoever made it, and **Redo** makes that change again. Both are for the
  whole room, and the chat says who did it. niketsu keeps the last 500
  changes, until it closes. In a room whose host runs a version of niketsu
  from before undo, both stay disabled.

A name too long for its row ends in `…`. **Show full name** shows the
whole name of the video under the cursor: in the window `Ctrl+I`; in the
terminal `f`, and `Ctrl+F` where you type. It works in the searches and
the other lists as well.

An added video lands below the selected one, or at the end when none is
selected. A search lists the 1,000 videos that match best and says so when
there are more: type more of the name to find one that is not among them.

A video whose name is in the warning colour, with a `!` at the end of its
row, is not in your library: you have no file for it. The playlist says how
many of its videos are not in your library. You can still watch one when
someone shares it.

## Watch together

Set yourself **Ready** when you are. Playback starts once every user is ready
and has the video loaded. Pausing, starting and jumping to another position
apply to the whole room, and the chat says who did it. A player that has to
buffer pauses the room until it has caught up.

## Share a video

**Share this video** offers your copy of the playing video to the room.
A user who does not have it chooses **Stream from another user** and watches
your copy as it plays. **Stop sharing** ends the offer.

Sharing ends when the room plays another video, unless **Keep sharing** is
on.

## Settings

A setting takes effect when you change it and is saved at the same time; what
you type as Relay or Port, when you press `Enter`, or **Confirm** in the
window. There is nothing to apply
and no file to edit, but the file is there:
`~/.config/niketsu/config.toml` on Linux, and the place your system keeps
configuration in elsewhere.

| Setting | In `config.toml` | What it is |
|---|---|---|
| Username | `username` | The name the room knows you by. If it is taken, the room gives you another for as long as you stay. |
| Room | `room` | The room you join. |
| Password | `password` | The password of that room. It is kept in your system's keyring (the Secret Service on Linux, the Keychain on macOS, the Credential Manager on Windows) and in `config.toml` only where there is none, as plain text. A password already in the file moves to the keyring the next time niketsu starts. |
| Relay | `relay` | The address of the relay that rooms are found through. `relay.niketsu.de` unless you change it; a nightly starts with `relay.nightly.niketsu.de`. |
| Port | `port` | The port of the relay. `7766` unless you change it. |
| Join on start | `auto_connect` | Join the last room when niketsu starts. |
| Keep sharing | `auto_share` | Go on sharing with each new playing video that is in your library. |
| Library folders | `media_dirs` | The folders your library is scanned from. |

**Restore defaults** sets the relay, the port and the two switches back. Your
library folders and what you typed to join a room stay.

The theme is kept apart from these, for the window in `iced.toml` and for the
terminal in `ratatui.toml`, next to `config.toml`.

## Help

In the window, **Help** (`F1`) lists every action, what it does, and what
triggers it besides its button: a key, a double click, a drag. Each part of
the window is a tab on its left. What you type into its filter shows the
actions of every part that fit: by a part of their name, a key, or words of
what they do. Resting the pointer on a button says its key.

Every button of the window has a key that works while you type in a field:

| Key | Does |
|---|---|
| `F1` | Help |
| `Ctrl+P` | Settings |
| `Ctrl+F` | Search library |
| `Ctrl+Shift+F` | Search playlist |
| `Ctrl+G` | Go to playing video |
| `Ctrl+R` | Show recently added |
| `Ctrl+O` | Open saved playlist |
| `F5` | Rescan library, or stop the scan |
| `Ctrl+Space` | Ready |
| `Ctrl+Shift+S` | Share this video, or stop sharing |
| `Ctrl+Shift+X` | Stream from another user |

On macOS it is `Cmd` in place of `Ctrl`, and **Ready** is `Space` alone.

In the terminal the bottom row lists the keys of the pane you are in. `?`
opens the help, which lists every action and its key; `/` in it filters them
as the window's does, `Enter` keeps the filter and `Esc` drops it. `Space`
opens the menu.

`:` opens the command line, where an action is typed by its short name and
what it is done to follows: `rescan`, `play Harbour Lights - 01.mkv`, `join
"movie night" secret`, `mv "Harbour Lights - 01.mkv" 3`. The help's tab of
the command line lists every command as it is typed. A word with a space in
it goes in double quotes where something follows it; positions count from 1.
Above the line is a table of the commands that fit what you typed. Once you
have chosen one, it shows what the command takes, like `mv <video>
<position>`, what it does, and below what fits what you are typing. `Tab`
fills in the next of them, `Shift+Tab` the one before; `Up` and `Down` bring
back the lines you typed before. Once you press `Enter`, the bottom row shows
briefly that the command ran, or why it did not.

## The mouse in the terminal

A click enters a pane and puts the cursor on the row under the pointer. A
double click plays a video of the playlist, adds what a search found, the
recently added videos or the saved playlists list, and goes to a video of the
playlist that you searched for. A right click opens the menu. The wheel moves
through the list under the pointer, also while you write a message. In an
overlay a click goes to a field, turns a switch or does an entry of the menu;
beside it, it closes the overlay. In the help a click on the line that names a
tab turns to the next, or, on its left half, to the one before.

While niketsu runs, your terminal selects text with `Shift` held: `Shift` and
drag. In iTerm2 and the Terminal of macOS it is `Option`. In tmux the mouse
reaches niketsu only with tmux's own option on: `set -g mouse on`.

## On Android

The app is for phones and tablets with Android 9 or later.
[Download](./downloads.md) it on the phone and open the file; Android asks
once whether your browser may install apps. It brings its own mpv. Rooms and
everything in them are the same, and what this page calls the window is spread
over the screen:

<img src="./images/niketsu_app.png" alt="The app on a phone, in a room: the video, and the chat below it" style="max-height: 40rem; max-width: 100%;"/>

- A touch on the video shows its controls, with full screen at the bottom
  right.
- Below the video is a row with the name of the playing video and **Ready**.
  While a video plays, the button before **Ready** opens the playback's
  options, where you also share the video, and closes them again. On a full
  screen that button is on the video.
- Below that, the room's bar says which room you are in and who it waits for.
  The three glyphs at its end choose what lies below it: the chat, the
  playlist or the users. On a wide screen the playlist stays below the video,
  the room's bar heads the column beside it, and its two glyphs choose the
  chat or the users there.
- A touch on a video of the playlist plays it. Hold one to pick it, then touch
  others to pick more: you can remove them, or drag them by the grip at the
  end of their rows. To move a single video, hold it and drag it right away.
- The `+` above the playlist adds videos below the playing one, from your
  library, the clipboard or a saved playlist. The videos you added to your
  library lately are at the top there, until you type something. While your
  library has no folders, **Add folder** stands there in their place.
- The three dots at the top lead to the library folders, the themes, the
  settings and the help. A folder is picked in Android's own dialog.

When you leave niketsu while a video plays, it goes on in a small window. Close
that, or lock the phone, and you pause the room. If nothing plays when you
leave, you are not ready from then on. Set yourself **Ready** again when you are
back. A call or another app that takes the sound pauses as well, and so does
pulling out your headphones.

You stay in the room until you leave niketsu for good: swipe it away among the
recent apps, or pull down the list at the top of the screen and press **Quit**
under niketsu. Until then the phone stays awake for the room, which takes some
of its battery.

A web page with a video, like one of YouTube, does not play on Android; the
address of a video file does. Over mobile data some networks let no other user
reach your phone, and you cannot join a room there. Use a Wi-Fi then.

## In a browser

niketsu also runs as a page in Firefox or Chromium on a computer:
[open it](https://sevenautumns.github.io/niketsu/app/), or the address of
someone who [serves it](#run-your-own-relay) with their own relay. Join a room
with your name, the room and its password, and choose **Library folders** in
the menu, the three dots at the top. **Add folder** opens the browser's
dialog: pick the folder with the videos of the playlist. The page looks and
works as the app on Android does, with a click for a touch; `Esc` and the
browser's **Back** go back. Rest the mouse on a button that shows only a
glyph to read its name. With the mouse over a video of the playlist, its
grip shows at the end of the row: click it to pick the video, or drag it to
move the video right away.

<img src="./images/niketsu_page.png" alt="The page in a wide browser window, in a room: the chat beside the video, the playlist below it" style="max-width: 100%;"/>

The browser keeps your name, the room, the relay and the theme, and the
playlists of your rooms. It keeps neither the password nor the folders: pick
them again each time you open the page.

What a page cannot do yet:

- share a video, or stream one from another user: everyone needs the video
  in their own library
- scan a folder again: pick it again to take in what is new
- choose an audio or subtitle track
- run in Safari or in the browser of a phone

## When something does not work

What niketsu could not do, it says in the chat. For more detail start it with
`--log-level-chat debug`; `niketsu --help` lists the other options. On Android
`adb logcat -s niketsu` shows the details.

## Run your own relay

Users find each other through a relay. niketsu uses the one at
`relay.niketsu.de` unless you set another, and a nightly the one at
`relay.nightly.niketsu.de`: users who want to meet set the same. To run your own, [build](./building.md) or
[download](./downloads.md) `niketsu-relay` and start it:

```bash
niketsu-relay
```

It listens on port `7766`, TCP and UDP; `--port` sets another. Everyone who
wants to meet through your relay then sets **Relay** and **Port** in their
settings to its address.

It also answers on UDP port `3478` (`--stun-port`), where a user's niketsu
asks at which address the rest of the internet sees it. A browser needs that
answer to reach users at home.

A browser reaches the relay over a WebSocket with TLS on port `443`. The relay
takes WebSockets without TLS on TCP port `7767` (`--websocket-port`), and
nginx in front of it brings TLS. Open these to the outside:

| Port | For |
|---|---|
| `7766`, TCP and UDP | niketsu on a computer or a phone |
| `3478`, UDP | the address a user is seen at |
| `443`, TCP | browsers, through nginx |

Keep `7767` closed to the outside. In nginx, inside `http`:

```nginx
# browsers by their address, which the relay cannot see behind nginx
limit_req_zone $binary_remote_addr zone=niketsu_new:10m rate=1r/m;
limit_conn_zone $binary_remote_addr zone=niketsu_open:10m;

server {
    listen 443 ssl;
    server_name relay.example.org;
    ssl_certificate     /etc/letsencrypt/live/relay.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/relay.example.org/privkey.pem;

    location / {
        proxy_pass http://127.0.0.1:7767;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        # a WebSocket stays open as long as its browser is in a room
        proxy_read_timeout 1d;
        proxy_send_timeout 1d;
        limit_req zone=niketsu_new burst=60 nodelay;
        limit_conn niketsu_open 20;
    }
}
```

The page itself is `niketsu-web.zip` from the [downloads](./downloads.md).
Unpack it, here into `/srv/niketsu-web`, and serve it from the same `server`
block, next to the `location /` above. The browser needs the right type for
each file, and the files are a few megabytes smaller compressed:

```nginx
    location /web/ {
        alias /srv/niketsu-web/;
        types {
            text/html html;
            text/javascript js mjs;
            application/wasm wasm;
            font/ttf ttf;
            text/plain txt;
        }
        gzip on;
        gzip_types text/javascript application/wasm font/ttf;
    }
```

To update the page, empty the folder and unpack the new one into it.

The page is then at `https://relay.example.org/web/`. It joins rooms through
`relay.niketsu.de` until a user sets **Relay** and **Port** in its settings, here
to `relay.example.org` and `443`.

Every browser comes in from nginx's own address. The relay limits what each
user asks of it by the user alone, and nginx limits browsers by address: 60
new WebSockets at once, then one a minute, and 20 open at a time.

The relay keeps its configuration in `~/.config/niketsu-relay/config.toml`:

```toml
keypair = [] # the relay's identity, written on its first start
port = 7766
stun_port = 3478
websocket_port = 7767
```

Leave `keypair` to the relay. It is made on the first start and saved, so the
relay keeps its identity when it restarts. If the port for STUN or for
WebSockets is taken, the relay says so and runs on without it.
