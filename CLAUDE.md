# CLAUDE.md

Notes for working in this repo. Only things that aren't already obvious from `ls`, `grep`, `cargo metadata`, or the workspace `Cargo.toml`.

## What this is

niketsu — mpv-based video sync between peers over libp2p. Cargo workspace: the library `niketsu` (room, network, what the UI shows), the desktop binary built on it, relay-server binary, mdbook docs.

## Build / dev environment — Nix

**Everything goes through Nix.** Direnv (`.envrc` → `use flake`) drops you into the dev shell automatically; if direnv isn't active, run `nix develop`. The shell provides the rust toolchain (fenix stable + latest rustfmt), mpv, treefmt, nixfmt, cargo-nextest, cargo-watch, mdbook, yt-dlp, jj, and the Windows cross-toolchain.

Each shell says, as it is entered, how to build and run a debug build of what it is for (its `shellHook` in `flake.nix`): a command that is added or renamed is changed there as well.

**Do not suggest `rustup`, `brew install mpv`, `apt install ...`, or any host-level installs.** If a tool is missing, the answer is to add it to the flake's `devShells.default` or to enter the shell.

Common commands:

```bash
cargo build --release                      # everything
cargo build --release --bin niketsu        # desktop client only
cargo build --release --bin niketsu-relay
cargo nextest run --tests                  # tests, without building the examples; `nix flake check` runs it without --tests, which keeps them compiling
cargo insta review                         # look at and accept changed TUI screen snapshots
treefmt                                    # rustfmt + nixfmt across the tree — use this instead of `cargo fmt`
nix build .#niketsu-desktop
nix build .#niketsu-relay
nix build .#niketsu-book                   # the book, as the folder to serve
nix build .#niketsu-web                    # the page, as the folder to serve; .#niketsu-web-zip is the one file that is released
nix flake check                            # what CI runs: clippy, the format, the tests of Rust and of the app's screens, the workflows (`checks` in flake.nix)
book/pictures.sh window terminal           # the book's pictures of the window and the TUI, taken anew
```

The book shows a picture of each front end in a room (`book/src/images/niketsu_iced.png`, `niketsu_ratatui.png`, and of the app's screens `niketsu_app.png` on a phone and `niketsu_page.png` in a page). `book/pictures.sh` takes them anew: the window and the TUI from their scene examples, on a screen of Xvfb's that nobody sees (1280x800, the window in software, the TUI in an xterm, both in the fonts the shell brings, `NIKETSU_PICTURE_FONTS`), and the app's from the tests that draw its screens (`Pictures.kt`), which Gradle runs: the page's is those screens at the size of a browser's window, not what a browser drew. Without arguments it takes all of them and so wants the shell `.#android`; `window`, `terminal` and `app` choose, and a part that fails keeps no other from being taken. Nothing compares a picture with what a front end shows now: look at them, and commit them with the change. The TUI takes of the state it starts with only who the user is, so `ratatui_scene` shows it the scene as a change, once it runs. A session's sandbox denies Unix sockets, and so Xvfb and nix: no session runs it.

```bash
nix develop .#android -c book/pictures.sh  # all three
```

`client/testlab` (`niketsu-testlab`) is what the tests that need all of niketsu are made of: users, each a whole core with a fake player, library and storage, read through what its UI is shown; a real relay; and the network between them. It is nobody's dependency and is never published. A scenario says what must eventually hold (`eventually`), never sleeps for a fixed time, and places its peers through `Net` and a `Home`, so that the lab's network of routers takes loopback's place without a change to it: `let net = Net::loopback().await; let alice = net.home().desktop("alice", &[]).await.hosting().await;`. A scenario over libp2p on loopback goes in its `tests/wire`. A rule of the room is tested as a value beside its code, and the protocol between cores in memory in `client/core/tests/dance`; the testlab is for what needs the real network. `client/testlab/REQUIREMENTS.md` lists what niketsu has to do, which test proves each behaviour at which level, and where a new test goes.

The lab (`Net::lab()`, Linux only) puts the same homes behind routers of their own, in Linux network namespaces with the kernel's NAT (`patchbay`, behind the testlab's own `Nat` and `Link`): `net.home().behind(Nat::Symmetric).over(Link::phone_on_a_train())`. A home there stands behind `Nat::Home` unless it says otherwise, right at the internet unless `.hops(n)` puts routers between, which take from a packet's TTL; `Nat::Remembering` is a router that remembers a packet that came to it unasked, and in `Net::lab_with_ipv6()` a home may be on IPv6 alone (`.on_ipv6()`); on loopback a NAT or a link is a mistake of the scenario and panics. A scenario that needs a NAT, a link that is slow or loses packets, or a second router goes in `tests/lab`; one written for both networks is a function of the testlab's `src/scenario.rs` that takes the homes its peers stand in. A failing lab test shows what each peer logged at INFO, each line with the peer's name, and what each home was set to; `TESTLAB_LOG=1` logs everything, on loopback too, and `TESTLAB_LOG=late` keeps it in memory and writes it only when the scenario fails, for a failure that does not come while every line is written. The lab's tests run with one command, one at a time:

```bash
client/testlab/lab.sh                 # nextest's profile `lab`; a test's name after it runs that one
```

It needs user namespaces, the kernel's modules for bridges, veths, netem, tbf and nftables, and `nft`, `tc` and `ip` (in the dev shell), and says in one line what is missing; `Net::lab()` panics with the same line. A session's sandbox denies user namespaces, so no session runs it. nextest's default profile leaves it out (`.config/nextest.toml`), and so does the coverage, by tarpaulin's `--cfg tarpaulin`. CI runs it in a job of its own (`.github/workflows/lab.yml`), which first lifts Ubuntu's AppArmor rule against user namespaces and loads the modules.

`nix develop .#android -c client/ffi/kotlin/smoke.sh` tries the Kotlin bindings on the JVM: users meet at a real relay and stream a video from each other, with a player of the app's and with mpv. `client/ffi/kotlin/android.sh` in the same shell runs the same on the Android that adb reaches, where mpv also draws into a surface, and with `--build` only links the library for it.

No phone is needed: `client/ffi/kotlin/emulator.sh` boots an Android on this machine, which wants KVM.

```bash
# boot, test, shut down
nix develop .#emulator -c client/ffi/kotlin/emulator.sh -- nix develop .#android -c client/ffi/kotlin/android.sh
# a phone in a window, to use by hand, until Ctrl+C
nix develop .#emulator -c client/ffi/kotlin/emulator.sh --window
```

The app for Android is built with Gradle, which builds its part of Rust as well:

```bash
nix develop .#android -c gradle -p client/android assembleDebug   # app/build/outputs/apk/debug
nix develop .#android -c gradle -p client/android installDebug    # on the Android that adb reaches; -Pabis=x86_64 for the emulator alone
nix develop .#android -c gradle -p client/android assembleRelease -Pabis=arm64-v8a   # what CI releases; unsigned without NIKETSU_KEYSTORE
nix develop .#android -c gradle -p client/android assembleRelease -Pabis=arm64-v8a -Pnightly=$(git log -1 --format=%ct)   # the nightly: an app of its own (`de.autumnal.niketsu.nightly`), which installs beside the release
nix develop .#android -c gradle -p client/android :ui:jvmTest     # its screens, on this machine; with PICTURES=folder also as pictures
```

niketsu's log on an Android is `adb logcat -s niketsu`.

Both shells hold Google's SDK, under its own licence; the default shell does not. CI builds the app in the shell `.#android` (`.github/workflows/build-android.yml`), and for the nightly and a release signs it with the secrets `ANDROID_KEYSTORE` (base64) and `ANDROID_KEYSTORE_PASSWORD`; without them the nightly has no app, and a release fails. A workflow that enters that shell must not push the SDK to cachix (`skipPush`). The emulator is several GB: keep it out of every other shell and of what CI runs.

The library builds for a browser (WebAssembly) as well, which has no files:

```bash
nix develop .#web -c cargo check -p niketsu --target wasm32-unknown-unknown --no-default-features
nix develop .#web -c cargo check -p niketsu-ffi --target wasm32-unknown-unknown   # the bindings' face for a page
```

CI runs neither as such: the page's build (`.#niketsu-web-zip`) builds `niketsu-ffi` for wasm32, and with it the library with its default features off, which is what both check. `.#web` also holds the `wasm-bindgen` of the version in `Cargo.lock`; the two change together.

The library compiles for iOS as well. There is no app yet, and `niketsu-ffi` does not compile for it: `client/player/mpv/build.rs` refuses the target. The check wants a Mac with Xcode, which the shell takes the compiler and the SDK from; CI has one (`.github/workflows/build-ios.yml`).

```bash
nix develop .#ios -c cargo check -p niketsu --target aarch64-apple-ios
```

`client/webrtc` has a half for each side; nextest tests the native one. Its browser half is tested by a page in a headless Firefox against a native peer.

```bash
nix develop .#web -c client/webrtc/browser.sh   # needs firefox on the PATH, which the shell does not hold
```

The face of `client/ffi` for a page is tested the same way: a page with a `<video>` and no screens, in a headless Firefox, joins a room of the two desktops of the testlab's example `desk` and is driven as screens would drive it.

```bash
nix develop .#web -c client/ffi/browser.sh   # needs firefox and node (22 or later) on the PATH
```

The page is the app's screens in a browser, on niketsu's own WebAssembly (`client/android/web`). `.#web` has what builds it, without Google's SDK, and the fonts it fetches for Japanese and emoji, and for what is bold (`NIKETSU_FONTS`); CI builds it as `niketsu-web.zip` (`.#niketsu-web-zip`). All its files but `index.html` lie in a folder named by their content, which a `<base>` names, so that a cache never mixes two builds; what a nightly keeps in `localStorage` has keys of its own (`client/ffi/src/web/kept.rs`). A room in a browser is checked by `check.sh` beside it: without drawing always, through a probe that is never shipped and asks through the Kotlin the screens ask through; drawn where Firefox has WebGL (not in a sandbox), walking the page by clicks at the places it tells of, with pictures in `client/android/web/build/check/shots`. It says which it did. The browser's own full screen is checked only in a window (`WINDOW=1`): a headless Firefox is granted none.

```bash
nix develop .#web -c gradle -p client/android :web:page   # web/build/page, to serve as it is; :web:zip packs it
nix develop .#web -c client/android/web/check.sh          # needs firefox on the PATH; WINDOW=1 shows it
nix develop .#web -c client/android/web/room.sh           # the page in the same room, served for your own browser, until Ctrl+C
```

`nix build .#niketsu-web` builds the same page without the shell: naersk builds the Rust (`web.rust` in `flake.nix`, as `client/android/web/rust.sh` does in the shell; a flag that changes is changed in both), and Gradle takes it ready-made (`NIKETSU_WEB_RUST`) and downloads nothing but what `client/android/deps.json` names by its hash. After a change of a Kotlin dependency, of Gradle or of one of its plugins that file is written anew, and committed with the change:

```bash
client/android/update-deps.sh   # builds the page with the network open; a new file has to be known to git first
```

In Nix's sandbox the tests of Rust have loopback and no `/etc/resolv.conf`, which libp2p reads as it starts: the check hands them one through `libredirect`. A test that needs more of the machine than that fails there alone.

### What CI builds

CI builds through the flake: a workflow chooses, signs, uploads and publishes, and calls no tool that builds. `.github/workflows/build.yml` builds the list `release` in `flake.nix` (package, system, the file's name in a release, the paths that make a pull request build it), so a package is added there and in no workflow. Its `channel` says how much of it: `check`, `nightly` or `release`. The check `workflows` of the flake runs `actionlint` and fails on a workflow that calls `nix develop`, `cargo`, `gradle` or `mdbook`, unless `ownCommands` in `flake.nix` names it with its reason: the app for Android, the check for iOS, the lab and the coverage.

### The nightly

Features go into the branch `experimental`, which is merged into `main` when it is fit to release.

A push to the branch `experimental` makes the nightly (`.github/workflows/nightly.yaml`), once the checks and the builds have passed: the release `nightly` is replaced whole, and its text names the commit and what changed since the last. Started by hand it makes the nightly of the branch it is started on. `main` is checked and built, and publishes nothing (`branch.yaml`). A nightly starts with a relay of its own: what is built with `NIKETSU_NIGHTLY` set (the packages `…-nightly` of the flake, which the list `release` names beside the released ones, and the app with `-Pnightly`) takes `relay.nightly.niketsu.de` (`client/core/src/config.rs`).

### GitHub Pages

`.github/workflows/pages.yaml` puts the whole site together on every deploy, always on `main`: the book from `main`, the page of the latest release at `/niketsu/app/` and the nightly's at `/niketsu/app/nightly/`, each from the `niketsu-web.zip` of its release. Publishing either one starts it again.

### A release

A tag `vX.Y.Z` on a commit of `main` starts `.github/workflows/release.yaml`. The tag has to be the version in the workspace's `Cargo.toml`, and that version needs its text, `.github/release-notes/vX.Y.Z.md`. Once the checks, the lab and the builds have passed it makes a draft with `SHA256SUMS`, which a maintainer tries and then publishes. Started by hand, on any branch, it is a rehearsal: it builds the same, signs the app, and publishes nothing.

### Which check is due after which change

Run a check after a change of what its row names. The whole commands, with the shell each one enters, are above.

| Check | Command | After a change of | Run by CI | Needs beyond the default shell |
|---|---|---|---|---|
| the tests | `cargo nextest run --tests` | any Rust | every pull request and `main`, by `nix flake check`, without `--tests` (`check.yaml`) | — |
| the TUI's screens | `cargo insta review` | a screen of the TUI, once nextest says a snapshot changed | a snapshot not reviewed fails the tests | — |
| format | `treefmt` | any file | every pull request and `main`, by `nix flake check` (`check.yaml`) | — |
| clippy, and the tests, the format and the app's screens as CI runs them | `nix flake check` | anything, before a pull request | every pull request and `main` (`check.yaml`) | — |
| the workflows | `nix flake check` | `.github/workflows`, the list `release` in `flake.nix` | every pull request and `main` (`check.yaml`) | — |
| the lab | `client/testlab/lab.sh` | how peers reach each other: core, communicator, webrtc, the library, relay, protocol, the testlab | `main`, a release, and a pull request within its paths (`lab.yml`) | Linux with user namespaces (not in a session's sandbox) and the kernel's modules |
| the library and the bindings for a browser | the two `cargo check`s for wasm32 | core or communicator (both); `client/ffi` (the second) | in effect, by the page's build (`build.yml`) | `.#web` |
| the library for iOS | `cargo check -p niketsu --target aarch64-apple-ios` | core, communicator, webrtc, protocol | `main`, and a pull request within its paths (`build-ios.yml`) | `.#ios`, a Mac with Xcode |
| the browser half of WebRTC | `client/webrtc/browser.sh` | `client/webrtc`, `web-sys`, `wasm-bindgen` | no | `.#web`, firefox |
| the bindings in a page | `client/ffi/browser.sh` | `client/ffi`, how a page reaches the relay and its peers | no | `.#web`, firefox, node 22 or later |
| the app's screens in a page | `client/android/web/check.sh` | the screens (`client/android/ui`), `client/android/web`, the names `client/ffi/src/web/json.rs` hands over | no; the page is built (`build.yml`) | `.#web`, firefox; WebGL to draw |
| the Kotlin bindings on the JVM | `client/ffi/kotlin/smoke.sh` | `client/ffi`, UniFFI's version, `niketsu-mpv` | no | `.#android` |
| the same on Android | `client/ffi/kotlin/android.sh`, without a phone inside `emulator.sh` | what is Android's own: `client/ffi/src/android.rs`, `client/ffi/kotlin/android` (`SurfaceScreen`, `AndroidContext`), the NDK, mpv for Android | no | `.#android`; a phone over adb, or `.#emulator` and KVM |
| the app's screens | `gradle -p client/android :ui:jvmTest` | `client/android/ui` | every pull request and `main`, by `nix flake check` (`check.yaml`) | `.#android` |
| the book's pictures | `book/pictures.sh` | what a front end shows in a room: the main screen of the window or the TUI, the app's room upright, the scene (`client/examples/scene`, `Scene.kt`) | no | Linux; `.#android` for the app's; Unix sockets (not in a session's sandbox) |

Runtime: the client requires `mpv` to be reachable, which the nix shell provides on macOS.

## Version control — jj *and* git

This is a **jj-colocated** repo: `.jj` and `.git` exist side by side. Either tool works; pick whichever fits the task.

- Run `jj st` or `git status` before assuming a state — the user toggles between them.
- jj is usually nicer for local history rewrites; git is needed for `gh` (PRs, CI checks). `main` is the trunk on both sides.
- The branch shown by `git status` may read `HEAD` (detached) when jj is driving — that's not a bug, it's the colocation. Use `jj log -r 'present(@)|trunk()'` for the jj-side view.

## Workspace layout

```
client/                       niketsu-desktop (the binary `niketsu`: mpv, a UI and the user's files on the library; entry: src/main.rs)
client/niketsu/               niketsu (the library: core + communicator behind `Niketsu::builder()`, re-exports what a platform needs)
client/ffi/                   niketsu-ffi: the library for Kotlin and Swift, through UniFFI (traits an app implements, `State`/`Watch`), and for a page, through wasm-bindgen (src/web/); Kotlin that goes with it in kotlin/
client/android/               the app for Android: ui/ are the Compose screens, which know nothing of Android, app/ fills them from client/ffi; web/ puts them in a page, on client/ffi's face for a browser
client/core/                  niketsu-core: traits, CoreModel, the event loop
client/communicator/          niketsu-communicator: libp2p (one ordered stream per member to the host, request-response for file chunks, the line to the relay and the hole punch, QUIC/TCP)
client/webrtc/                niketsu-webrtc: a libp2p transport over one WebRTC data channel, str0m natively and the browser's own in a page
client/player/mpv/            niketsu-mpv: libmpv FFI; reads other peers' files through mpv's stream callbacks
client/testlab/               niketsu-testlab: users, a relay and the network between them, for tests; its scenarios in tests/wire (loopback) and tests/lab (behind NATs, lab.sh); nobody's dependency
client/ui/iced/               niketsu-iced (feature-gated GUI)
client/ui/ratatui/            niketsu-ratatui (feature-gated TUI)
relay/                        niketsu-relay (room/auth server that introduces peers over their lines; carries nothing between them)
protocol/                     niketsu-protocol: the auth wire types client and relay share, and the line's (`punch.rs`, `frame.rs`)
book/                         mdbook user docs
```

Workspace `Cargo.toml` pins shared dep versions — check there before assuming a crate's version.

## Architecture — the non-obvious bits

- **`Niketsu::builder()` is the one way to start niketsu** (`client/niketsu/src/lib.rs`). It makes the chunk routes, the communicator and the video provider, and gives a `UiModel` and a future. A platform hands in its player, file database and storage. The library makes no tokio runtime and asks for no thread, and nothing of the desktop (mpv, iced, ratatui, clap, Cocoa) may be in its tree: `cargo tree -p niketsu -e normal`. `CoreBuilder` is for the tests of core and communicator.
- **The bindings are a platform, not a part of the library** (`client/ffi`): they bring the tokio runtime and pass on what an app brings. Words, tones and what can be done come from core's view models, as in the two front ends: a getter of `State` calls one, and decides nothing. An app that brings no `Player` gets mpv (`Mpv::embedded`) and draws its controls around a `Screen`; what its user does there is seen as a change of mpv that core did not ask for, as in mpv's own window. One mpv at a time wakes its process (`EVENT_WAKER`). The words an app needs are in `words.rs`, which mirrors core's enums: a new `Action` is added there as well. A name of JNA's (`Library`, `Structure`, …) cannot be one of ours: the generated Kotlin would mean the other. The target chooses the face (the cfg `uniffi`, set by `build.rs`): in a browser the same view is handed to a page through wasm-bindgen (`src/web`), the records as JSON by the names of the app's `Shown` and `Words`, and the page brings its `<video>`, `localStorage` and the folders its user picked. What a platform cannot do (`CANNOT`, handed to the builder) is offered nowhere.
- **The room state is a value the core owns** (`RoomState` in `client/core/src/room/state.rs`: playlist, selected video, timeline, users). Nothing asks the player what the room's video, position or play state is; the player is an output device that reports only what its own user did.
- **A core is the authority or a follower** (`Role` in `client/core/src/room.rs`). The authority (the room's host, or a core in no room) runs `RoomState::apply(peer, intent, now)`, which holds every rule of the room, and publishes the result. A follower sends its intent and takes the host's state once the host has handled it (`User.handled`); it never applies its own intent. Both bring player, UI and sharing in line through the one `CoreModel::follow`.
- **Time is a parameter in pure code.** `apply` and `Timeline` take `now` (`n0_future::time::Instant`); only event handlers read the clock. Test room rules as plain values next to the code, not through the dance harness.
- **Core ↔ communicator is three messages out** (`OutgoingMessage`: room state and line from the host, intent from a client) and `IncomingMessage` in. A message the session's role does not send is dropped in `Role::run`.
- **The room travels on one stream per member** (`client/communicator/src/p2p/stream.rs`, `libp2p-stream`). A client joins by opening it with its member tag; the stream's order is the order of the room's messages, and its end is the one failure signal: the host's core hears the member leave, the client's session ends with `Stop::HostLost`. Nothing is acknowledged or retried. File chunks stay request-response.
- **The relay introduces, and carries nothing** (`protocol/src/punch.rs`, `introducer.rs`, `relay/src/line.rs`, `client/communicator/src/p2p/line.rs`, `punch.rs`). Every peer keeps a line to the relay (`/niketsu-punch/1`, `libp2p-stream`); a relay without it is older, and the user is told it needs a newer niketsu. A guest asks to meet its host (`Meet`); the relay tells the host where it sees the guest (`Open`), the host opens its NAT with packets from QUIC's own socket that die on the way (TTL 2 to 4, then further, `platform/native/nat.rs`; libp2p's own punch where the socket is not found) and says `Opened`, and the guest dials (`Dial`), again after 1, 3 and 7 s, for 20 s at most. Two members meet the same way through their host, over the room's stream. The relay hands a peer only the address it sees the other at, never one a peer names, except a few private ones to a guest at the host's own public address; each message has a maximum size, and each peer a rate. There are no relay circuits and no fallback: where no direct connection comes about, joining fails and says so. A second direct connection to a peer is closed once the first carries the room.
- **A browser reaches a peer over one WebRTC data channel** (`client/webrtc`). Offer and answer are descriptions as fields (fingerprint, ufrag, pwd, setup, and up to 16 candidates, its addresses), from which the SDP is written again; the channel is a byte stream that noise and yamux go on top of, as over TCP, and the one who offers dials. A connection's address is `/webrtc/certhash/…`. ICE "disconnected" ends nothing: pings above decide. The swarm's own connection timeout (10 s in libp2p's builder) also bounds the open. Offer and answer go over the line through the relay, or through the host between two members, offered by whoever asked to meet when either side is a browser (`p2p/meet.rs`). The relay answers STUN on UDP 3478 (`stun_port`, told to peers in `AuthResponse`) and takes plain WebSockets on 7767 (`websocket_port`), behind nginx's TLS on 443, where a page dials `wss`.
- **Event-loop dispatch via `EventHandler`.** `Core::run_loop` in `client/core/src/lib.rs` is a `tokio::select!` across every subsystem (communicator, player, UI, video_provider, file_database, heartbeat). Each event type implements `EventHandler::handle(&mut CoreModel)` and mutates state + fans out side effects. To add an event: define the struct, impl `EventHandler`, wire it into the matching enum (usually via `enum_dispatch`). Don't create side channels — go through the loop.
- **Subsystems behind traits in `niketsu-core`.** `CommunicatorTrait`, `MediaPlayerTrait`, `FileDatabaseTrait`, `VideoProviderTrait`. All are `#[cfg_attr(test, mockall::automock)]`; core tests use the generated `Mock*Trait` types.
- **Core writes `config.toml`, through its `Storage`** (`client/core/src/storage.rs`). A handler changes the config through `CoreModel::commit`, which shows it to the UI (`UiState.config`) and hands it to `Storage::save_config`; the playlist of a room goes the same way. `Files` is the one storage there is: it writes into the folders and keeps the password in the `PasswordStore` it is given. `CoreBuilder` has no default for it on purpose: a test hands in `MockStorage` or a fake, so none reads or writes the user's files. **The library knows no folder of the user, no keyring and no log file**: the desktop binary picks them (`client/src/main.rs`, `keyring.rs`, `logging.rs`). The saved playlists are in the `UiState` as well; a front end asks for them to be read again with `UiModel::read_saved_playlists`. The TUI writes only its theme (`ratatui.toml`), through the `ThemeSaver` its `App` is handed, which a test replaces. The iced window writes only what is its own, theme and pane split (`iced.toml`), when either changes, through the `IcedConfigSaver` in its `Flags`.
- **Where a video is, is the library's `Location`**: a path, or the URI a platform names a file by (Android's `content://`). Only the platform's `FileDatabaseTrait` and its player look into it. A file is opened to be shared with `FileDatabaseTrait::open`, which every library implements: the video provider reads whatever that gives, not only files.
- **The library runs on platforms without files, threads or tokio's clock** (a browser). `n0_future::time` and `n0_future::task` in core and communicator, not tokio's and not `std::time::Instant`: on a desktop they are tokio's, in a browser tokio's compile and panic when called. A test may use tokio's. What reads or writes files of the user's is behind the feature `files`, on by default, in files of its own (`file_database/folders.rs`, `storage/files.rs`, `config/file.rs`, `ui/folders.rs`). The workspace's `tokio` has only what a browser has too; a program asks for `full`. What a platform reaches other peers with (transports, the relay's address, mDNS) is in `client/communicator/src/p2p/platform/`, and core hands over only the relay's name and port.
- **What the UI shows is one value, `UiState`, in a `tokio::sync::watch` channel** (`client/core/src/ui/state.rs`). Core holds the only sender (`CoreModel.ui`) and changes the state with `send_modify`, or `send_if_modified` with `ui::set`, which wakes nobody when nothing changed. A front end holds a receiver of its own in its `UiModel`, takes a clone of the state whenever it changes, and compares the parts it draws with the clone it had: the large ones are `Arc`s, compared with `Arc::ptr_eq`. Add UI-visible state as a field there, not as a channel or a flag. Core has stopped when the sender is gone: `changed()` returns an error. Never hold a `borrow()` across an `.await` or a draw. `ui::set` compares with `==`, and `FileEntry` is equal by name alone, so the library is published with `send_modify`.
- **What a user did is shown before the room confirms it, by core.** The handler of the event puts it into the `UiState` (`CoreModel::change_playlist`, `VideoChange`) and asks the room. A follower leaves the playlist and the video it shows alone until it has taken a state in which the host handled everything asked so far (`ClientSync::answered`). A UI writes nothing of the state. An edit of the playlist says what changed and names the videos (`PlaylistChange`), not the resulting list and not rows: either may be out of date when core handles it.
- **UI → core is mpsc-only.** UIs emit `UserInterfaceEvent`s through an unbounded channel that `run_loop` drains, by the commands of `UiModel`. The UI never touches `CoreModel` directly. `CoreBuilder::build` gives the core and its `UiModel`; `ui::channel` gives the bare channels to a test or a mock core.
- **macOS threading.**
  - Ratatui: mpv needs `NSApplication` on the main thread, so app logic runs on a background thread and main runs the Cocoa loop. See `client/src/main.rs`.
  - Iced: iced/winit already owns the main thread; mpv plays inside that.
- **Iced is on 0.14.** Overlay layout calls `as_widget_mut()` (not `as_widget()`). Older snippets / model suggestions targeting 0.13 won't compile cleanly — adapt.

## UI design — read before touching `client/ui` or `client/core/src/ui`

**`client/ui/DESIGN.md` is the standard for all three front ends. Consistency between them outranks any local improvement.** Read it before adding or changing anything a user can see. All of them meet it. The app's screens (`client/android/ui`) are one for Android, the page and iOS later: a platform draws nothing of its own but the picture of the video, and where it needs them to differ, core says what it does not offer, or the shared screens change for every platform.

The rules that most often get broken:

- **Decide it once, in core.** Words, what an action does, where an added video lands, what gets saved, how a chat line reads. A UI crate only draws and binds input. No user-visible string literal, no playlist or config edit, in `client/ui/*`.
- **Every UI or none.** A new capability goes into the core-set table (DESIGN.md §3) and is answered in every UI in the same change, or the table records the gap.
- **A feature is a module** (DESIGN.md §9). One module of core holds its state, rules, words and tests; each front end has one file that draws it and binds its input; gluing it in is rows of the existing tables and one call. The folder browser is the example (core `ui/folders.rs`, iced `widget/browse.rs`, the TUI's `widget/media`).
- **Use the vocabulary** (DESIGN.md §4): Library, not database; Join room, not login/connect; and so on.
- **Colour by `Tone`, sizes by token.** No literal colour and no numeric literal in a view. The themes of the window and of the app for Android are one list, `niketsu_core::ui::Theme`; the TUI has its own.
- **Saving is implicit and core's job.** No save button; no UI writes `config.toml`.
- **Added videos go after the selected playlist entry**, at the end when nothing is selected.
- **Several rows are selected through `niketsu_core::ui::Selection`**: a cursor and the rows taken in with it, positions only. A list of either UI keeps one in place of a cursor of its own, so that what moving the cursor does to a selection is decided once.
- **The normal state shows no badge**; a button is named by its verb, not by the current state.
- **A key of the TUI is a row in its keymap** (`client/ui/ratatui/src/keymap.rs`), answered in `RatatuiView::perform`. Footer, help, menu and command line are written from that table; no other file names a key.
- **A control of iced sends its `Action` as its message**, answered in `ViewModel::perform` (`client/ui/iced/src/perform.rs`), one match without a wildcard like the TUI's. Another message exists only for what an action cannot carry: typed text, a clicked row, where a video was dropped. All are handled through the one `MessageHandler`.
- **A key of iced is a row in its table of shortcuts** (`client/ui/iced/src/shortcuts.rs`), which also lists every action the window offers and what the mouse does to a row. A key press is looked up in it and the help is written from it; no other file names a key.

Five checks hold this up. The TUI's screens are snapshots (`client/ui/ratatui/src/view/tests.rs`, `insta`): a change to a screen fails until its snapshot is reviewed and committed. `client/core/tests/vocabulary.rs` fails on a string, of Rust or of the app's Kotlin, or a doc comment `niketsu --help` is written from, that says a word of DESIGN.md §4's "Never say" column or of the further words of §8; it excuses no file. Each UI crate has a `clippy.toml` that bans literal colours, and in iced the button styles that show a state: only `theme.rs` (TUI) and `styling.rs` (iced) name one. The iced window is tested without a window (`client/ui/iced/src/tests.rs`, `iced_test`): a click or a key goes into its laid-out view, and the test reads what core is asked for. That checks what the window does and says, not how it looks. Tests of core's `ui::Problem`, `LineError` and the communicator's reasons a room ends for fail on an error that ends in no full stop, and on a status of core's that ends in one (DESIGN.md §8).

To look at the TUI without mpv or a relay: `cargo run -p niketsu-desktop --no-default-features --features ratatui --example ratatui` (mock core). Set `XDG_CONFIG_HOME` to a scratch directory first — the UI writes its theme there. The iced window runs on the same mock core with `--features iced --example iced`, and on a scene that holds still with `--example iced_scene` (`SCENE=room|sharing|stream|alone|start`); it writes `iced.toml` there when its theme or its split changes. `--features ratatui --example ratatui_scene` shows the TUI on the same scene, from the one module both take it from (`client/examples/scene/mod.rs`); the book's pictures are taken from the two, by `book/pictures.sh`. Inside tmux, set it in the session's own command (`tmux new-session -d … "env XDG_CONFIG_HOME=… cargo run …"`): a tmux server that is already running does not pass on the environment of the shell that asks for the session.

## Code style

- `rustfmt.toml`: `group_imports = "StdExternalCrate"`, `imports_granularity = "Module"`. Use `treefmt`, not `cargo fmt`, so `.nix` files get formatted too.
- Edition 2024 across the workspace.
- `enum_dispatch` is used heavily on hot dispatch paths — when adding a message or event, follow the surrounding pattern instead of switching to `dyn Trait`.

## Runtime config

`Files::load_config()` (`client/core/src/storage.rs`) reads `~/.config/niketsu/config.toml` (or platform equivalent). Fields: `username`, `media_dirs`, `relay`, `port`, `room`, `password`, `auto_connect`, `auto_share`. Default relay is `relay.niketsu.de:7766` (443 in a page); a build with `NIKETSU_NIGHTLY` set takes `relay.nightly.niketsu.de`. `--auto-connect` on the command line holds for the run (`Config::join_this_run`, never written); ask `Config::joins_on_start()` whether niketsu joins as it starts.
