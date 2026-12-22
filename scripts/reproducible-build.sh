#!/usr/bin/env bash
# VER-19: reproducible build recipe (Linux/macOS; scripts/reproducible-build.ps1 is the Windows twin).
# Usage: scripts/reproducible-build.sh [cargo build args...]   (default: --release -p app --bin orion)
# Prints the SHA-256 of the built binary on stdout; diagnostics go to stderr.
set -euo pipefail
src="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$src"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
sysroot="$(rustc --print sysroot)"
# Embedded build id and any timestamp derive from the commit, never from the machine or clock.
export ORION_BUILD_ID="${ORION_BUILD_ID:-$(git rev-parse HEAD 2>/dev/null || echo unknown)}"
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || echo 0)}"
export CARGO_INCREMENTAL=0
export RUSTFLAGS="--remap-path-prefix=$src=/orion --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$rustup_home=/rustup --remap-path-prefix=$sysroot=/rust-sysroot ${RUSTFLAGS_EXTRA:-}"
if [ "$#" -eq 0 ]; then set -- --release -p app --bin orion; fi
echo "reproducible build: src=$src ORION_BUILD_ID=$ORION_BUILD_ID SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH" >&2
cargo build --locked "$@" >&2
bin="${REPRO_BIN:-target/release/orion}"
sha256sum "$bin" | cut -d' ' -f1
