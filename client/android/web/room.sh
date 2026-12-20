#!/usr/bin/env bash
# A room to try the page in by hand: the page as the tree is now, and a room
# on this machine for it, with a relay, alice who hosts and bob (the testlab's
# example `desk`), at http://localhost:8000/?ws=17801, until Ctrl+C. For what
# check.sh cannot show: how the screens look and feel, an input method in the
# chat, another browser. In the shell `nix develop .#web`, from anywhere.
#
#   client/android/web/room.sh            for your own browser
#   client/android/web/room.sh firefox    opens a Firefox of its own, with a new profile
#
# What it prints says how to join, where the two videos are that the room
# plays, and what can be typed to do what alice does.
set -euo pipefail
cd "$(dirname "$0")/../../.."
cargo build -p niketsu-testlab --example desk
gradle -p client/android --console=plain :web:page
target=${CARGO_TARGET_DIR:-target}
room=$target/page-room
mkdir -p "$room/videos"
if [ ! -f "$room/videos/ep1.webm" ]; then
    echo "making a video of five minutes, once"
    mpv --no-config --really-quiet --ovc=libvpx --oac=libvorbis --o="$room/videos/ep1.webm" \
        'av://lavfi:testsrc=duration=300:size=640x360:rate=25' \
        --audio-file='av://lavfi:sine=frequency=330:duration=300' 2>/dev/null
fi
# the same under the other name the room's playlist has
cp -n "$room/videos/ep1.webm" "$room/videos/ep2.webm"
exec node client/android/web/room.mjs "$room" "$target/debug/examples/desk" client/android/web/build/page "${1:-}"
