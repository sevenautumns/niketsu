#!/usr/bin/env bash
# Writes deps.json anew: what Gradle downloads for the packages of the flake,
# each file with its hash. Due when a dependency of the Kotlin changes, or
# Gradle or a plugin of it; `nix build .#niketsu-web` and `nix flake check`
# fail until then. It builds the page and runs the tests of the screens with
# the network open, in a sandbox of its own (nixpkgs' `gradle.fetchDeps`). On
# x86_64 Linux, which is what CI tests the screens on; from anywhere, in any
# shell.
set -euo pipefail
cd "$(dirname "$0")/../.."
"$(nix build --no-link --print-out-paths .#niketsu-web.mitmCache.updateScript)"
