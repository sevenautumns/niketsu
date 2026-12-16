#!/usr/bin/env bash
# What the app has of Rust, for Gradle, which calls this: into $1/jni the
# library with mpv's, and into $1/kotlin the Kotlin of the bindings. The other
# arguments are the ABIs to build for.
set -euo pipefail
out=$1
shift
cd "$(dirname "$0")/../.."

cargo ndk "${@/#/--target=}" --platform 28 --output-dir "$out/jni" build -p niketsu-ffi
for abi in "$@"; do
    cp -u --no-preserve=mode "$MPV_SOURCE/jni/$abi"/*.so "$out/jni/$abi"
    # mpv's wrapper for Java and what if-watch builds beside itself: nothing
    # loads either
    rm -f "$out/jni/$abi"/{libplayer,libif_watch}.so
done
cargo build -p niketsu-ffi
cargo run -q -p niketsu-ffi --features bindgen --bin uniffi-bindgen -- \
    generate "${CARGO_TARGET_DIR:-target}/debug/libniketsu_ffi.so" \
    --language kotlin --no-format --out-dir "$out/kotlin"
