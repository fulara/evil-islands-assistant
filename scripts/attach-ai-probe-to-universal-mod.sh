#!/usr/bin/env bash
set -euo pipefail

TARGET="i686-pc-windows-gnu"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DLL="$ROOT/target/$TARGET/release/ai_probe_plugin.dll"
EI_STARTER="${EI_STARTER:-$HOME/Games/ei-starter}"
MOD_DIR="$EI_STARTER/mods/Universal-Mod"
CONFIG_REG="$MOD_DIR/config.reg"
DECODER="$ROOT/tools/reg_decode/reg2ini.exe"
ENCODER="$ROOT/tools/reg_encode/Ini2Reg.exe"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
echo "Deprecated: plugin attach is not the default automation flow. Use ai-probe-gui plus ai-probe-agent.exe unless you are doing plugin research." >&2

if [[ ! -f "$DLL" ]]; then
  echo "Missing built DLL: $DLL" >&2
  echo "Run: $ROOT/scripts/build-ai-probe-plugin.sh" >&2
  exit 2
fi

if [[ ! -f "$CONFIG_REG" ]]; then
  echo "Missing Universal Mod config: $CONFIG_REG" >&2
  exit 2
fi

if [[ ! -f "$DECODER" || ! -f "$ENCODER" ]]; then
  echo "Missing Nival reg converter tools under $ROOT/tools" >&2
  exit 2
fi

cp "$DLL" "$MOD_DIR/ai_probe_plugin.dll"

BACKUP="$CONFIG_REG.before-ai-probe"
if [[ ! -f "$BACKUP" ]]; then
  cp "$CONFIG_REG" "$BACKUP"
fi

INI="$TMP_DIR/config.ini"

WINEPREFIX="${WINEPREFIX:-$HOME/Games/evil-islands}" wine "$DECODER" "$CONFIG_REG" > "$INI"

python3 - "$INI" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
lines = path.read_text(encoding="cp1251", errors="replace").splitlines()
out = []
in_dev = False
saw_dev = False
saw_plugin = False

for line in lines:
    stripped = line.strip()
    is_section = stripped.startswith("[") and stripped.endswith("]")

    if is_section:
        if in_dev and not saw_plugin:
            out.append("Plugin=ai_probe_plugin.dll")
            saw_plugin = True
        in_dev = stripped.lower() == "[dev]"
        if in_dev:
            saw_dev = True
        out.append(line)
        continue

    if in_dev and stripped.lower().startswith("plugin="):
        out.append("Plugin=ai_probe_plugin.dll")
        saw_plugin = True
        continue

    out.append(line)

if saw_dev:
    if in_dev and not saw_plugin:
        out.append("Plugin=ai_probe_plugin.dll")
else:
    if out and out[-1].strip():
        out.append("")
    out.append("[DEV]")
    out.append("Plugin=ai_probe_plugin.dll")

path.write_text("\r\n".join(out) + "\r\n", encoding="cp1251")
PY

WINEPREFIX="${WINEPREFIX:-$HOME/Games/evil-islands}" wine "$ENCODER" "$INI"
cp "${INI%.ini}.reg" "$CONFIG_REG"

echo "Attached ai_probe_plugin.dll to Universal Mod."
echo "DLL: $MOD_DIR/ai_probe_plugin.dll"
echo "Config backup: $BACKUP"
echo "Expected log after launching Universal Mod: $MOD_DIR/ai_probe.log"
