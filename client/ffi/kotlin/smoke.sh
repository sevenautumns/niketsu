#!/usr/bin/env bash
# Runs smoke/Smoke.kt on this machine's JVM: builds the bindings and a relay,
# writes the Kotlin of the bindings, and lets two users meet. In the shell
# `nix develop .#android`, from anywhere.
set -euo pipefail
cd "$(dirname "$0")/../../.."
cargo build -p niketsu-ffi -p niketsu-relay
target=${CARGO_TARGET_DIR:-target}/debug
out=$(mktemp -d)
trap 'kill "${relay:-}" 2>/dev/null || true; rm -rf "$out"' EXIT

cargo run -q -p niketsu-ffi --features bindgen --bin uniffi-bindgen -- \
    generate "$target/libniketsu_ffi.so" --language kotlin --no-format --out-dir "$out/generated"
classpath="$JNA_JAR:$COROUTINES_JAR"
kotlinc -nowarn -classpath "$classpath" -d "$out/smoke.jar" \
    "$out/generated" client/ffi/kotlin/{src,smoke}

port=$((20000 + RANDOM % 20000))
XDG_CONFIG_HOME="$out/relay" "$target/niketsu-relay" --port "$port" &
relay=$!
# mpv starts only where a number is written with a point
LC_ALL=C.UTF-8 java -cp "$out/smoke.jar:$classpath:$KOTLIN_STDLIB" -Djna.library.path="$target" \
    SmokeKt 127.0.0.1 "$port" "$out/home"
