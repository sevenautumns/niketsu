#!/usr/bin/env bash
# What the app has of Rust, for Gradle, which calls this: into $2/jni the
# library with mpv's, and into $2/kotlin the Kotlin of the bindings. $1 is
# debug or release, the other arguments are the ABIs to build for.
set -euo pipefail
profile=(--profile "${1/debug/dev}")
out=$2
shift 2
cd "$(dirname "$0")/../.."

cargo ndk "${@/#/--target=}" --platform 28 --output-dir "$out/jni" build -p niketsu-ffi "${profile[@]}"
for abi in "$@"; do
    cp -u --no-preserve=mode "$MPV_SOURCE/jni/$abi"/*.so "$out/jni/$abi"
    # mpv's wrapper for Java and what if-watch builds beside itself: nothing
    # loads either
    rm -f "$out/jni/$abi"/{libplayer,libif_watch}.so
done
# the Kotlin is the same for both
cargo build -p niketsu-ffi
cargo run -q -p niketsu-ffi --features bindgen --bin uniffi-bindgen -- \
    generate "${CARGO_TARGET_DIR:-target}/debug/libniketsu_ffi.so" \
    --language kotlin --no-format --out-dir "$out/kotlin"
