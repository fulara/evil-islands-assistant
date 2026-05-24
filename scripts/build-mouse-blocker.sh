#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
echo "scripts/build-mouse-blocker.sh is deprecated; building ai-probe-agent instead." >&2
exec "$ROOT_DIR/scripts/build-ai-probe-agent.sh"
