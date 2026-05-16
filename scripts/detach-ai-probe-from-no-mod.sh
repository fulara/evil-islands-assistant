#!/usr/bin/env bash
set -euo pipefail

EI_STARTER="${EI_STARTER:-$HOME/Games/ei-starter}"
MOD_DIR="$EI_STARTER/mods/.0"
CONFIG_REG="$MOD_DIR/config.reg"
BACKUP="$CONFIG_REG.before-ai-probe"

if [[ ! -f "$BACKUP" ]]; then
  echo "Missing backup: $BACKUP" >&2
  exit 2
fi

cp "$CONFIG_REG" "$CONFIG_REG.before-detach-ai-probe"
cp "$BACKUP" "$CONFIG_REG"
rm -f "$MOD_DIR/ai_probe_plugin.dll"

echo "Detached AI probe from no-mod entry."
echo "Restored: $CONFIG_REG"
echo "Saved current probed config as: $CONFIG_REG.before-detach-ai-probe"
