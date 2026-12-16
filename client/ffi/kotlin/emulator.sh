#!/usr/bin/env bash
# Boots an Android without a window for android.sh, and stays in the
# foreground; Ctrl+C ends it. In the shell `nix develop .#emulator`, from
# anywhere; once it has booted, run android.sh in the shell that one needs.
# Wants KVM. Its disk is in the target folder, so `cargo clean` removes it.
# What is passed goes to the emulator.
set -euo pipefail
cd "$(dirname "$0")/../../.."
[ -w /dev/kvm ] || { echo "no access to /dev/kvm: is $USER in its group?" >&2 && exit 1; }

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
hw.lcd.width=320
hw.lcd.height=480
hw.lcd.density=160
disk.dataPartition.size=2G
image.sysdir.1=$image/
I

(
    adb=$ANDROID_HOME/platform-tools/adb
    until [ "$("$adb" -e shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
        sleep 2
    done
    echo "=== booted: run client/ffi/kotlin/android.sh"
) &
waiting=$!
trap 'kill "$waiting" 2>/dev/null || true' EXIT

# Drawn in software: the drivers of a host that is not NixOS do not load here.
"$ANDROID_HOME/emulator/emulator" -avd niketsu -no-window -no-audio -no-snapshot \
    -no-boot-anim -no-metrics -gpu swiftshader_indirect "$@"
