# AI Probe Plugin

Minimal EIStarter/addon plugin used to verify that a custom Rust DLL can be loaded in-process by `addon.dll`.

## What it does

The plugin exports the EI addon plugin entrypoints:

```text
EntryBeforePatch
EntryAfterPatch
AddonMustReloadConfig
GetPluginVersion
GetPluginName
```

On `EntryBeforePatch` and `EntryAfterPatch`, it appends one line to `ai_probe.log` under the active mod directory. When attached to Universal Mod, the log path is:

```text
~/Games/ei-starter/mods/Universal-Mod/ai_probe.log
```

## Build prerequisites

The game/addon is 32-bit, so the plugin must be built for 32-bit Windows GNU:

```bash
rustup target add i686-pc-windows-gnu
sudo dnf install mingw32-gcc
```

## Build

```bash
./scripts/build-ai-probe-plugin.sh
```

Expected output DLL:

```text
target/i686-pc-windows-gnu/release/ai_probe_plugin.dll
```

## Install into EIStarter files

```bash
./scripts/install-ai-probe-mod.sh
```

This creates a staging copy:

```text
~/Games/ei-starter/mods/AIProbe/config.ini
~/Games/ei-starter/mods/AIProbe/ai_probe_plugin.dll
```

The script intentionally does **not** edit `starter.config`. Do not switch the normal EIStarter setup to:

```text
UsingINIconfigs=True
```

because Universal Mod and the normal “no mods” entry use `config.reg`, and `.ini` mode changes the mod list.

## Attach to Universal Mod

Preferred path:

```bash
./scripts/attach-ai-probe-to-universal-mod.sh
```

This:

1. copies `ai_probe_plugin.dll` into `~/Games/ei-starter/mods/Universal-Mod/`;
2. backs up Universal Mod config to:
   ```text
   ~/Games/ei-starter/mods/Universal-Mod/config.reg.before-ai-probe
   ```
3. decodes Universal Mod's binary `config.reg`;
4. adds/updates:
   ```ini
   [DEV]
   Plugin=ai_probe_plugin.dll
   ```
5. encodes the config back to `config.reg`.

## Test

1. Run EIStarter.
2. Start Universal Mod.
3. Check:

```text
~/Games/ei-starter/mods/Universal-Mod/ai_probe.log
```

Success means the Rust plugin loaded and addon called both entrypoints.
