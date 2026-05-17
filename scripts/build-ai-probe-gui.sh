#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

cargo build \
  --manifest-path "$ROOT/Cargo.toml" \
  -p ai-probe-gui \
  --release

echo "$ROOT/target/release/ai-probe-gui"
