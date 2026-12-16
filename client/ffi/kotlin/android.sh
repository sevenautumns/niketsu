#!/usr/bin/env bash
# Runs smoke/Smoke.kt on the Android that adb reaches: a phone with USB
# debugging, or an emulator. Everything goes into one folder of
# /data/local/tmp, which is removed afterwards; nothing is installed. The
# relay runs on the device as well. In the shell `nix develop .#android`,
# from anywhere; --build only builds.
set -euo pipefail
cd "$(dirname "$0")/../../.."
adb=$ANDROID_HOME/platform-tools/adb
abi=x86_64
[ "${1:-}" = --build ] || abi=$("$adb" shell getprop ro.product.cpu.abi | tr -d '\r')
case $abi in
    x86_64) triple=x86_64-linux-android jna=android-x86-64 ;;
    arm64-v8a) triple=aarch64-linux-android jna=android-aarch64 ;;
    *) echo "no build for an Android of $abi" >&2 && exit 1 ;;
esac

cargo ndk -t "$abi" --platform 28 build -p niketsu-ffi -p niketsu-relay
target=${CARGO_TARGET_DIR:-target}/$triple/debug
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cargo run -q -p niketsu-ffi --features bindgen --bin uniffi-bindgen -- \
    generate "$target/libniketsu_ffi.so" --language kotlin --no-format --out-dir "$out/generated"

sdk=$ANDROID_HOME/platforms/android-$ANDROID_PLATFORM/android.jar
kotlinc -nowarn -classpath "$JNA_JAR:$COROUTINES_JAR:$sdk" -d "$out/smoke.jar" \
    "$out/generated" client/ffi/kotlin/{src,smoke,android,smoke-android}
mkdir "$out/push"
"$(ls -d "$ANDROID_HOME"/build-tools/*/ | tail -1)d8" --min-api 28 --lib "$sdk" \
    --output "$out/push/smoke.jar" \
    "$out/smoke.jar" "$JNA_JAR" "$COROUTINES_JAR" "$KOTLIN_STDLIB"
unzip -q -j "$JNA_ANDROID/$jna.jar" libjnidispatch.so -d "$out/push"
for built in libniketsu_ffi.so niketsu-relay; do
    "$(ls "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin/llvm-strip)" \
        -o "$out/push/$built" "$target/$built"
done
# mpv and what it needs, without the bindings that come with it
cp "$MPV_SOURCE/jni/$abi"/*.so "$out/push"
rm -f "$out/push/libplayer.so"
[ "${1:-}" != --build ] || { ls -l "$out/push" && exit 0; }

there=/data/local/tmp/niketsu-smoke
clean="pkill niketsu-relay; rm -rf $there"
trap '"$adb" shell "$clean"; rm -rf "$out"' EXIT
"$adb" shell "$clean"
"$adb" push -q "$out/push" "$there"
port=$((20000 + RANDOM % 20000))
# Only the relay goes to the background, and holds nothing of adb's: adb waits
# for whoever still has its output.
"$adb" shell "cd $there && chmod 755 niketsu-relay && { HOME=$there \
    XDG_CONFIG_HOME=$there/relay nohup ./niketsu-relay --port $port \
    </dev/null >relay.log 2>&1 & }"
"$adb" shell "cd $there && CLASSPATH=$there/smoke.jar LD_LIBRARY_PATH=$there TMPDIR=$there \
    app_process -Djava.library.path=$there -Djna.library.path=$there -Djava.io.tmpdir=$there \
    $there OnAndroid 127.0.0.1 $port $there/home"
