#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${MOUSE_BLOCKER_TARGET:-i686-pc-windows-gnu}"

cargo build \
  --manifest-path "$ROOT_DIR/Cargo.toml" \
  --package mouse-blocker \
  --target "$TARGET" \
  --release

EXE="$ROOT_DIR/target/$TARGET/release/mouse-blocker.exe"
printf '%s\n' "$EXE"
