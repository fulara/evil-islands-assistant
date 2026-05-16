#!/usr/bin/env bash
set -euo pipefail

TARGET="i686-pc-windows-gnu"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if ! rustup target list --installed | grep -qx "$TARGET"; then
  echo "Rust target $TARGET is not installed." >&2
  echo "Run: rustup target add $TARGET" >&2
  exit 2
fi

if ! command -v i686-w64-mingw32-gcc >/dev/null 2>&1; then
  echo "Missing MinGW 32-bit linker: i686-w64-mingw32-gcc" >&2
  echo "On Fedora install: sudo dnf install mingw32-gcc" >&2
  exit 2
fi

cargo build \
  --manifest-path "$ROOT/Cargo.toml" \
  -p ai-probe-plugin \
  --target "$TARGET" \
  --release

echo "$ROOT/target/$TARGET/release/ai_probe_plugin.dll"
