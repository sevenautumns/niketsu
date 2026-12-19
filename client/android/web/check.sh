#!/usr/bin/env bash
# A room in a browser, checked: the page in a Firefox of its own, in a room
# with two users on desktops (the communicator's example `desk`), which it
# joins over the relay's WebSocket and meets over WebRTC. check.mjs does what
# the browser allows and says which: without drawing always (the probe, which
# asks through the Kotlin the screens ask through), and drawn where it has
# WebGL (the page, walked by clicks and keys, with pictures). WINDOW=1 shows
# the Firefox, which is also where the browser's own full screen is checked: a
# headless one is granted none. In the shell `nix develop .#web`, from
# anywhere; Firefox has to be on the PATH, which the shell does not hold.
set -euo pipefail
cd "$(dirname "$0")/../../.."
cargo build -p niketsu-communicator --example desk
gradle -p client/android --console=plain :web:page :web:probe
target=${CARGO_TARGET_DIR:-target}
out=$(mktemp -d)
keep=client/android/web/build/check
trap 'rm -rf "$keep"; mkdir -p "$keep"; cp -r "$out/shots" "$keep/" 2>/dev/null || true; rm -rf "$out"' EXIT

# a video of 90 seconds that every user has under the names of the playlist
mpv --no-config --really-quiet --no-audio --ovc=libvpx --o="$out/film.webm" \
    'av://lavfi:testsrc=duration=90:size=64x48:rate=5' 2>/dev/null
node client/android/web/check.mjs "$out" "$target/debug/examples/desk" client/android/web/build
