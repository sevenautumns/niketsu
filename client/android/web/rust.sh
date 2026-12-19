#!/usr/bin/env bash
# niketsu's own WebAssembly for the page, for Gradle, which calls this: into
# $1 the library of client/ffi for a browser, built for size (the profile
# `web` of the workspace), and the JavaScript that wasm-bindgen writes for it.
set -euo pipefail
out=$1
cd "$(dirname "$0")/../../.."
cargo build -p niketsu-ffi --target wasm32-unknown-unknown --profile web
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir "$out" \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/web/niketsu_ffi.wasm"
