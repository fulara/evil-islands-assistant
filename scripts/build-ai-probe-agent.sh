#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${AI_PROBE_AGENT_TARGET:-x86_64-pc-windows-gnu}"
if [[ -d /opt/homebrew/bin ]]; then
  PATH="/opt/homebrew/bin:$PATH"
fi

cargo build \
  --manifest-path "$ROOT_DIR/Cargo.toml" \
  --package ai-probe-agent \
  --target "$TARGET" \
  --release

EXE="$ROOT_DIR/target/$TARGET/release/ai-probe-agent.exe"
printf '%s\n' "$EXE"
