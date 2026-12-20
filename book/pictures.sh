#!/usr/bin/env bash
# Takes the book's pictures of the three front ends anew: the window and the
# TUI on the scene their examples share (`iced_scene`, `ratatui_scene`,
# client/examples/scene), and the app's screens, on a phone and in a page, as
# their tests draw them (client/android/ui, Pictures.kt). Run it after a
# change of what one of them shows in a room, look at the pictures, and commit
# them.
#
#   nix develop .#android -c book/pictures.sh             # all of them
#   nix develop -c book/pictures.sh window terminal       # the two the default shell can
#
# Nothing shows on the screen of whoever runs it. The window and an xterm with
# the TUI are drawn on a screen of Xvfb's, the window in software, both in the
# fonts of the shell; the app's screens are drawn by Gradle, which the shell
# `.#android` has, without a screen. The screens are one for Android, a page
# and iOS: the page's picture is these screens at the size of a browser's
# window, not what a browser drew (client/android/web/check.sh takes that).
#
# A part that fails does not keep the others from being taken.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
images="$root/book/src/images"
examples="${CARGO_TARGET_DIR:-$root/target}/debug/examples"
# the size of the two pictures of the desktop, and of the screen they are taken on
WIDTH=1280
HEIGHT=800
# the terminal that fills it, in cells of 10x20, which DejaVu Sans Mono at 12 has
COLUMNS_ROWS=128x40
# which of the pictures of the app's screens the book shows: a phone held
# upright in a room, and a page as wide as a screen, which is drawn at twice
# the size the book shows it in
PHONE_PICTURE=chat-dark.png
PAGE_PICTURE=page-wide-dark.png

fail() {
    echo "book/pictures.sh: $*" >&2
    exit 1
}

# What the pictures asked for are taken with is there, or it is said in which
# shell it is.
need() {
    local tool
    for tool in "$@"; do
        command -v "$tool" > /dev/null || fail "$tool is missing: run it in its shell, $shell -c book/pictures.sh $asked"
    done
}

# The id of the window that `xdotool search` finds with these arguments, once
# it is there.
shown() {
    local id
    for _ in $(seq 60); do
        id=$(xdotool search --onlyvisible "$@" 2> /dev/null | tail -n 1 || true)
        if [ -n "$id" ]; then
            echo "$id"
            return
        fi
        sleep 0.5
    done
    return 1
}

# Puts a picture into the book, and says so. One that is not of the size
# meant is kept as well: whoever looks at it is told to look twice.
keep() {
    local taken=$1 name=$2 meant=$3 size
    mv "$taken" "$images/$name"
    size=$(identify -format '%wx%h' "$images/$name")
    echo "took $images/$name"
    [ "$size" = "$meant" ] || echo "book/pictures.sh: $name is $size where $meant was meant: look whether it is whole" >&2
}

window() {
    local home pid id
    home=$(mktemp -d -p "$scratch")
    # the fonts are the shell's: the window is drawn in whatever sans serif a
    # machine has, and where that has no bold face, in another font
    XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" ICED_BACKEND=tiny-skia \
        FONTCONFIG_FILE="$NIKETSU_PICTURE_FONTS" "$examples/iced_scene" > "$home/log" 2>&1 &
    pid=$!
    id=$(shown --pid "$pid") || {
        kill "$pid" 2> /dev/null || true
        cat "$home/log" >&2
        fail "the window did not come up"
    }
    xdotool windowsize "$id" "$WIDTH" "$HEIGHT"
    xdotool windowmove "$id" 0 0
    # off the split between the panes, which shows a pointer that is on it
    xdotool mousemove 300 500
    sleep 3
    import -window root "$home/window.png"
    kill "$pid" 2> /dev/null || true
    wait "$pid" 2> /dev/null || true
    keep "$home/window.png" niketsu_iced.png "${WIDTH}x${HEIGHT}"
}

terminal() {
    local home pid id
    home=$(mktemp -d -p "$scratch")
    mkdir -p "$home/config/niketsu" "$home/data"
    # -bw 0: no window manager is there, and the border X gives a window
    # would push the last column and the last row off the screen
    FONTCONFIG_FILE="$NIKETSU_PICTURE_FONTS" xterm -fa "DejaVu Sans Mono" -fs 12 \
        -geometry "$COLUMNS_ROWS+0+0" -bw 0 -b 0 +sb -bg '#1e1e1e' -fg '#d4d4d4' \
        -e env XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" TERM=xterm-256color \
        "$examples/ratatui_scene" &
    pid=$!
    id=$(shown --class xterm) || {
        kill "$pid" 2> /dev/null || true
        fail "the xterm did not come up"
    }
    sleep 3
    import -window "$id" "$home/terminal.png"
    kill "$pid" 2> /dev/null || true
    wait "$pid" 2> /dev/null || true
    keep "$home/terminal.png" niketsu_ratatui.png "${WIDTH}x${HEIGHT}"
}

app() {
    local out
    out=$(mktemp -d -p "$scratch")
    # --rerun: Gradle would not run a test again whose sources are as they were
    PICTURES="$out" gradle -p "$root/client/android" :ui:jvmTest --rerun --tests '*Pictures'
    [ -f "$out/$PHONE_PICTURE" ] && [ -f "$out/$PAGE_PICTURE" ] ||
        fail "the tests of the app's screens drew no $PHONE_PICTURE or no $PAGE_PICTURE"
    keep "$out/$PHONE_PICTURE" niketsu_app.png 720x1500
    magick "$out/$PAGE_PICTURE" -resize 50% "$out/page.png"
    keep "$out/page.png" niketsu_page.png "${WIDTH}x${HEIGHT}"
}

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

# Each part is a run of its own, so that one that fails ends alone.
taken() {
    local part failed=0
    for part in "$@"; do
        NIKETSU_PICTURES_RUN=part "$0" "$part" || failed=1
    done
    return $failed
}

case "${NIKETSU_PICTURES_RUN:-}" in
    part)
        "$1"
        exit
        ;;
    # on the screen of Xvfb's, where the first run has put itself
    screen)
        taken "$@"
        exit
        ;;
esac

asked="$*"
[ $# -gt 0 ] || set -- window terminal app
desktop=()
phone=()
for part in "$@"; do
    case "$part" in
        window | terminal) desktop+=("$part") ;;
        app) phone=(app) ;;
        *) fail "there is no picture of '$part': window, terminal or app" ;;
    esac
done

shell="nix develop"
[ ${#phone[@]} -eq 0 ] || shell="nix develop .#android"
if [ ${#desktop[@]} -gt 0 ]; then
    need cargo xvfb-run xdotool xterm import identify
    [ -n "${NIKETSU_PICTURE_FONTS:-}" ] || fail "the fonts of the pictures are missing: run it in its shell, $shell -c book/pictures.sh $asked"
fi
[ ${#phone[@]} -eq 0 ] || need gradle magick identify

failed=0
if [ ${#desktop[@]} -gt 0 ]; then
    cargo build --manifest-path "$root/Cargo.toml" -p niketsu-desktop \
        --example iced_scene --example ratatui_scene
    # the scene is the one of `SCENE` unset, and the window goes to Xvfb's
    # screen, not to a Wayland that this one may have
    env -u SCENE -u WAYLAND_DISPLAY -u WAYLAND_SOCKET NIKETSU_PICTURES_RUN=screen \
        xvfb-run -a -s "-screen 0 ${WIDTH}x${HEIGHT}x24" "$0" "${desktop[@]}" || failed=1
fi
[ ${#phone[@]} -eq 0 ] || taken app || failed=1

# every picture a page of the book shows is there
missing=$(grep -rhoE 'images/[A-Za-z0-9_.-]+' "$root/book/src" --include='*.md' | sort -u |
    while read -r image; do [ -f "$root/book/src/$image" ] || echo "$image"; done)
[ -z "$missing" ] || fail "the book shows pictures that are not there:" $missing
[ $failed -eq 0 ] || fail "not every picture was taken: see above"
