#!/usr/bin/env bash
# The face of the bindings for a browser (src/web): a page with niketsu and
# a <video>, and no screens, in a headless Firefox, in a room with two users
# on desktops (the communicator's example `desk`), which it joins over the
# relay's WebSocket and meets over WebRTC. browser.mjs drives the page as
# screens would and fails when a check does: the library of folders picked,
# the room, its chat and player both ways, what is not offered, and what the
# browser keeps. In the shell `nix develop .#web`, from anywhere; Firefox and
# Node (22 or later) have to be on the PATH.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -p niketsu-communicator --example desk
cargo build -p niketsu-ffi --target wasm32-unknown-unknown
target=${CARGO_TARGET_DIR:-target}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

wasm-bindgen --target web --no-typescript --out-dir "$out/page" \
    "$target/wasm32-unknown-unknown/debug/niketsu_ffi.wasm"
cp client/ffi/browser.html "$out/page/index.html"
# a video of 90 seconds that every user has under the names of the playlist
mpv --no-config --really-quiet --no-audio --ovc=libvpx --o="$out/page/film.webm" \
    'av://lavfi:testsrc=duration=90:size=64x48:rate=5' 2>/dev/null
node client/ffi/browser.mjs "$out" "$target/debug/examples/desk"
