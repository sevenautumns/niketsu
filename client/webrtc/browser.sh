#!/usr/bin/env bash
# The browser's half of niketsu-webrtc against the native half: the page of
# examples/page.rs, WebAssembly in a headless Firefox, meets the peer of
# examples/firefox.rs twice, once offering and once answering, over noise and
# yamux. Fails when anything does. In the shell `nix develop .#web`, from
# anywhere; Firefox has to be on the PATH.
#
# browser.sh [<Mbit/s> <round trip in ms>]: the two meet through a link
# slowed to that, and the page reports its rates there.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -p niketsu-webrtc --example firefox
cargo build -p niketsu-webrtc --example page --target wasm32-unknown-unknown
target=${CARGO_TARGET_DIR:-target}
out=$(mktemp -d)
trap 'kill "${native:-}" "${firefox:-}" 2>/dev/null || true; rm -rf "$out"' EXIT

wasm-bindgen --target web --no-typescript --out-dir "$out/pkg" \
    "$target/wasm32-unknown-unknown/debug/examples/page.wasm"

# Firefox offers its addresses on loopback, the one network a sandbox may
# have, only when asked to, and to a page that may use the microphone. With
# loopback alone it takes itself for offline after the first connection,
# unless it is told not to look.
mkdir "$out/profile"
cat > "$out/profile/user.js" <<'PREFS'
user_pref("network.manage-offline-status", false);
user_pref("media.peerconnection.ice.loopback", true);
user_pref("media.navigator.streams.fake", true);
user_pref("media.navigator.permission.disabled", true);
user_pref("permissions.default.microphone", 1);
user_pref("permissions.default.camera", 1);
PREFS

port=$((20000 + RANDOM % 20000))
"$target/debug/examples/firefox" "$out/pkg" "$port" "$@" &
native=$!
HOME="$out" firefox --headless --no-remote --profile "$out/profile" \
    "http://127.0.0.1:$port/" >"$out/firefox.log" 2>&1 &
firefox=$!
if ! wait "$native"; then
    echo "Firefox said:" >&2
    tail -n 20 "$out/firefox.log" >&2
    exit 1
fi
