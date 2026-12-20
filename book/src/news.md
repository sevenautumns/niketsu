# News <img src="./images/morning-coffee.gif" alt="Coffee Gopher" style="height: 3rem"/>

For nightly updates, check out [GitHub](https://github.com/sevenautumns/niketsu/releases).


## Latest Updates 📪

- **niketsu 1.0.0** — our first release with a version number, and it went straight to one
- An app for Android, so the room fits in your pocket
- niketsu as a library, with bindings for Kotlin and Swift
- A page for browsers, and relays that let them in
- Decentralized peer to peer connections via hole punching
- Home video sharing between clients
- Fuzzy search for easily adding videos
- Fully functional terminal client (tui) using ratatui

## Current Development 📭 

- Predictive and dynamic synchronization based on client caches
- Add docker image (and publish to the GitHub registry https://ghcr.io)

## Changelog 📤

Once a stable release is reached, changelogs will be added. It has been reached.

### 1.0.0

- **Android, at last**: an app for Android 9 or later (ARM64) that joins rooms, plays with the mpv it brings along, and shares the phone's own videos with the room. It even stays in the room when you wander off to another app.
- **niketsu, the library**: rooms, the network and everything a front end shows now live in the crate `niketsu`, with bindings for Kotlin (tried) and Swift (theoretically). Bring your own player — or don't, and get mpv.
- **A window that does everything the terminal does**: every setting, several videos at once, a search of the playlist, the recently added videos, the saved playlists, and a help that lists every key.
- **A terminal that listens to your mouse**: click, scroll, right click for the menu. Its command line now finishes your sentences.
- **Undo and Redo** for the playlist, for the whole room at once. Mistakes are a team sport now.
- **Your room password moved into the system's keyring**, out of `config.toml`. Settings save themselves as you change them.
- **The library only holds what mpv plays**. Your spreadsheets will have to watch from the sidelines.
- **Joining tells you what is going on**, at once, and what to do when it does not work out. Hole punches now aim at the port the NAT actually opened, and a host in your own network is reached right where it is.
- **The relay just makes introductions**: it tells two users when to punch, hands each the address it sees the other at, and carries nothing between them. No connection through the relay, no detour, no excuses: where no direct connection comes about, joining says so. A relay of 1.0.0 and a niketsu from before it do not get along; a niketsu of 1.0.0 tells you when a relay needs updating.
- **In a browser, too**: a page for Firefox and Chromium that wears the screens of the Android app. Pick a folder, join a room, watch in sync. It shares and streams nothing yet, so everyone brings their own copy of the video. niketsu 1.0.0 speaks WebRTC for it, and the relay answers STUN and takes WebSockets. Versions before 1.0.0 cannot share a room with a browser, nor a relay with 1.0.0.
- **For relay operators**: open UDP port 3478 and put nginx with TLS on 443 in front of port 7767, which stays closed to the outside. The same nginx serves the page. The whole ritual is in [Run your own relay](./usage.md#run-your-own-relay). Computers and phones need none of it.
- **GPL, version 3 or later**: niketsu was under the Apache License 2.0, and the relay and its protocol under the MIT License. What was published under those stays available under them.

