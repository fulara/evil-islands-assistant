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

On `EntryBeforePatch` and `EntryAfterPatch`, it appends diagnostics to `ai_probe.log` under the active mod directory. The current no-mod smoke-test path is:

```text
~/Games/ei-starter/mods/.0/ai_probe.log
```

Logged data includes:

- plugin entrypoint calls;
- process id and current directory;
- module base/size/entry/path for `game.exe`, `addon.dll`, and `ai_probe_plugin.dll`;
- byte dumps around selected known game-code addresses before and after addon patches;
- delayed resamples after roughly +5s, +20s, and +40s.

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

## Attach to no-mod entry

Preferred smoke-test path:

```bash
./scripts/attach-ai-probe-to-no-mod.sh
```

This:

1. copies `ai_probe_plugin.dll` into `~/Games/ei-starter/mods/.0/`;
2. backs up no-mod config to:
   ```text
   ~/Games/ei-starter/mods/.0/config.reg.before-ai-probe
   ```
3. decodes `.0/config.reg`;
4. adds/updates:
   ```ini
   [DEV]
   Plugin=ai_probe_plugin.dll
   ```
5. encodes the config back to `config.reg`.

## Attach to Universal Mod

Supported but not the current default:

```bash
./scripts/attach-ai-probe-to-universal-mod.sh
```

Use this only when we intentionally want to test the same plugin under Universal Mod.

## Test

1. Run EIStarter.
2. Start **bez modów**.
3. Check:

```text
~/Games/ei-starter/mods/.0/ai_probe.log
```

Success means the Rust plugin loaded and addon called both entrypoints.

Current observed result on `.0` / no-mod:

- plugin loading is stable;
- `AllowScriptsInMainMenu` is visibly patched by addon;
- the specific gameplay-oriented Lua patch sites probed so far stayed unchanged across startup and delayed samples, even after entering a map.

That result does **not** prove that no-mod has no useful script functionality. It only means these particular gameplay Lua wrapper sites do not obviously activate in the no-mod path. The next investigation should focus on how Universal Mod activates `main.lua` / `lua/*.lua`.
