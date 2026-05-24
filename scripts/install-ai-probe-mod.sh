#!/usr/bin/env bash
set -euo pipefail

TARGET="i686-pc-windows-gnu"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DLL="$ROOT/target/$TARGET/release/ai_probe_plugin.dll"
EI_STARTER="${EI_STARTER:-$HOME/Games/ei-starter}"
MOD_DIR="$EI_STARTER/mods/AIProbe"

echo "Deprecated: plugin install is not the default automation flow. Use ai-probe-gui plus ai-probe-agent.exe unless you are doing plugin research." >&2
if [[ ! -f "$DLL" ]]; then
  echo "Missing built DLL: $DLL" >&2
  echo "Run: $ROOT/scripts/build-ai-probe-plugin.sh" >&2
  exit 2
fi

mkdir -p "$MOD_DIR"
cp "$DLL" "$MOD_DIR/ai_probe_plugin.dll"
cat > "$MOD_DIR/config.ini" <<'INI'
[MOD]
Title=AI Opponent Probe
Author=aleksander
Date_DMY=16.05.2026
Version=0.1.0
GameSaves=0

[DEV]
Plugin=ai_probe_plugin.dll
INI


echo "Installed AIProbe files to: $MOD_DIR"
echo "This script intentionally does not edit starter.config."
echo "Do not switch EIStarter to UsingINIconfigs=True for the normal Universal-Mod setup."
echo "Next step: attach ai_probe_plugin.dll to an existing config.reg-based mod, or create a proper config.reg probe mod."
