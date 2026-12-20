#!/usr/bin/env bash
# Boots an Android on this machine, so that no test needs a phone. In the
# shell `nix develop .#emulator`, from anywhere:
#
#   emulator.sh [--window] [options of the emulator] [-- command]
#
# With a command it runs that once Android has booted, shuts Android down and
# ends as the command did; what the emulator says is in target/avd/log.
# Without one it stays in the foreground until Ctrl+C.
# --window shows a phone to use by hand, with sound; otherwise nothing is
# shown. Wants KVM. Its disk is in the target folder and keeps what was
# installed: -wipe-data starts it afresh, and `cargo clean` removes it.
set -euo pipefail
cd "$(dirname "$0")/../../.."
[ -w /dev/kvm ] || { echo "no access to /dev/kvm: is $USER in its group?" >&2 && exit 1; }

width=320 height=480 density=160
options=(-no-window -no-audio)
if [ "${1:-}" = --window ]; then
    shift
    width=720 height=1600 density=320
    options=()
    # its Qt is without Wayland, which a desktop may have asked every Qt for
    export QT_QPA_PLATFORM=xcb
fi
while [ $# -gt 0 ] && [ "$1" != -- ]; do
    options+=("$1")
    shift
done
[ $# -eq 0 ] || shift

image=$(cd "$ANDROID_HOME" && ls -d system-images/*/*/x86_64)
mkdir -p "${CARGO_TARGET_DIR:-target}/avd/niketsu.avd"
ANDROID_AVD_HOME=$(realpath "${CARGO_TARGET_DIR:-target}/avd")
export ANDROID_AVD_HOME ANDROID_SDK_ROOT=$ANDROID_HOME
cat >"$ANDROID_AVD_HOME/niketsu.ini" <<I
avd.ini.encoding=UTF-8
path=$ANDROID_AVD_HOME/niketsu.avd
I
cat >"$ANDROID_AVD_HOME/niketsu.avd/config.ini" <<I
abi.type=x86_64
hw.cpu.arch=x86_64
hw.cpu.ncore=4
hw.ramSize=4096
hw.lcd.width=$width
hw.lcd.height=$height
hw.lcd.density=$density
hw.keyboard=yes
hw.mainKeys=no
disk.dataPartition.size=2G
image.sysdir.1=$image/
I

# A port of its own, and adb is told of it: a phone that is plugged in, or
# another emulator, is left alone.
port=5580
export ANDROID_SERIAL=emulator-$port
adb=$ANDROID_HOME/platform-tools/adb

log=/dev/stderr
[ $# -eq 0 ] || log=$ANDROID_AVD_HOME/log

# Drawn in software: the drivers of a host that is not NixOS do not load here.
"$ANDROID_HOME/emulator/emulator" -avd niketsu -port $port -no-snapshot \
    -no-boot-anim -no-metrics -gpu swiftshader_indirect "${options[@]}" >"$log" 2>&1 &
emulator=$!
trap 'kill "$emulator" 2>/dev/null || true; wait "$emulator" || true' EXIT

until [ "$("$adb" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
    kill -0 "$emulator" 2>/dev/null || { echo "the emulator ended before it booted: $log" >&2 && exit 1; }
    sleep 2
done

if [ $# -eq 0 ]; then
    echo "=== booted: ANDROID_SERIAL=$ANDROID_SERIAL client/ffi/kotlin/android.sh"
    wait "$emulator"
else
    "$@"
fi
