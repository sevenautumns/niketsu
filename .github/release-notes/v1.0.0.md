niketsu 1.0.0 is the first release with a version number. It is a major one:
niketsu is now a library as well, with an app for Android and a page for
browsers on top of it.

## What is new since the nightly

### On Android

- An app for Android 9 or later (ARM64). It joins rooms, plays with the mpv it
  comes with, adds and shares the phone's own videos, plays videos of the web,
  keeps the room's password with the Android Keystore, and stays in the room
  when you leave it.

### In a browser

- A page for Firefox and Chromium on a computer, with the screens of the app
  for Android. It joins rooms, plays the videos of a folder you pick, in sync
  with the room, and has the chat, the playlist and the saved playlists. It
  shares no video and streams none from another user yet: everyone needs the
  video themselves. Whoever runs a relay serves the page.

### On the desktop

- The window does what the terminal does: every setting, several videos
  selected at once, a search of the playlist, the recently added videos, the
  saved playlists, and a help that lists every key.
- The terminal takes the mouse: a click goes to a pane and a row, the wheel
  scrolls, a right click opens the menu. Its command line completes what you
  type.
- Undo and Redo of the playlist, for the whole room.
- The room's password is kept in the system's keyring, and moves there from
  `config.toml`.
- Settings are saved as they change.
- The library holds only what mpv plays.
- Joining a room says at once what goes on, and what to do when it fails.
- A hole punch goes to the port the NAT opened, and a host in your own network
  is reached at its own addresses.
- niketsu is under the GPL, version 3 or later. It was under the Apache License
  2.0, and the relay and its protocol under the MIT License; what was published
  under those stays available under them.

### For those who build on niketsu

- The crate `niketsu` (`client/niketsu`) holds rooms, the network and what a
  front end shows, without a player or a user interface. A platform hands in
  its player and where things are kept.
- Bindings for Kotlin and Swift through UniFFI (`client/ffi`). The app for
  Android uses the Kotlin ones; the Swift ones are not tried yet.
- The crate builds for WebAssembly, and `client/ffi` hands it to a page
  through wasm-bindgen: the page for browsers is built on that.

### The relay

- It answers STUN on UDP port 3478 (`--stun-port`, `stun_port`), and tells
  users the port as it lets them in.
- It takes WebSockets without TLS on TCP port 7767 (`--websocket-port`,
  `websocket_port`), for browsers, with nginx and TLS in front of it.
- If either port is taken, the relay says so and runs on without it.

## Browsers and older versions

A browser can be in a room with niketsu 1.0.0 and later; niketsu older than
1.0.0 cannot be in a room with a browser.

Nothing else changes for anyone. A room holds 1.0.0 and the nightly before it
together; with a host of the older one, Undo and Redo are not offered. A relay
of 1.0.0 lets in the nightly, and 1.0.0 joins through an older relay.

## Running a relay

Computers and phones need none of this; it is for browsers.

- Open UDP port 3478, for STUN.
- Put nginx with TLS on port 443 in front of the WebSocket port 7767, and keep
  7767 closed to the outside. Behind nginx every browser comes from one
  address, so nginx limits them by theirs.
- Serve the page from the same nginx: `niketsu-web.zip`, unpacked.

What nginx needs, and the relay's settings, are in the book:
https://sevenautumns.github.io/niketsu/usage.html#run-your-own-relay

## Downloads

- Windows: `x86_64-niketsu-desktop-windows.zip`, with libmpv
- Android: `arm64-niketsu-android.apk`
- The page for browsers: `niketsu-web.zip`, for a web server
- The relay for Linux: `x86_64-linux-niketsu-relay`,
  `aarch64-linux-niketsu-relay`

For Linux and macOS, niketsu is built from source:
https://sevenautumns.github.io/niketsu/building.html
