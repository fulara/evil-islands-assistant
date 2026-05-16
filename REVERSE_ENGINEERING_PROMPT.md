# Reverse-engineering agent prompt

You are investigating how Evil Islands EIStarter/addon activates the Lua gameplay layer used by Universal Mod.

## Goal

Determine the minimal conditions required for addon.dll to load and use `Universal-Mod/main.lua` and `Universal-Mod/lua/*.lua`, especially the path that exposes gameplay helper functions such as `GetPlayerOfUnit`.

## Current facts

- Working repo: `~/repos/evil-islands`
- Working game install / Wine prefix: `~/Games/evil-islands`
- Working EIStarter install: `~/Games/ei-starter`
- Universal Mod directory: `~/Games/ei-starter/mods/Universal-Mod`
- A Rust probe plugin already loads successfully via `.0/config.reg` with `[DEV] Plugin=ai_probe_plugin.dll`.
- Probe results show:
  - plugin loads in `X:\Games\ei-starter\Engine\game.exe`;
  - addon patching is visible;
  - the specific gameplay Lua patch sites probed so far do not visibly change under `.0` / no-mod, even after entering a map and waiting.
- We do **not** want to depend on Universal Mod gameplay changes just to reach `GetPlayerOfUnit`-style helpers.

## What to find out

1. How does Universal Mod cause addon.dll to load and use `main.lua`?
2. Which exact config entries in `Universal-Mod/config.reg` are relevant?
3. Are the Lua gameplay replacements gated by:
   - config sections,
   - map type / multiplayer map,
   - script command activation,
   - addon patch path,
   - file presence / naming,
   - something else?
4. What is the smallest technical mod we could build that activates the same Lua path without bringing in Universal Mod balance/content changes?

## Files to inspect first

- `~/Games/ei-starter/mods/Universal-Mod/config.reg`
- decoded INI version already generated during prior work if present under `~/repos/evil-islands/tools/reg_decode/`
- `~/Games/ei-starter/mods/Universal-Mod/main.lua`
- `~/Games/ei-starter/mods/Universal-Mod/lua/*.lua`
- `~/Games/ei-starter/mods/Universal-Mod/addon.log`
- `~/Games/ei-starter/docs/whatnews.htm`
- `~/Games/ei-starter/addon.log`
- any converter tools under `~/repos/evil-islands/tools/reg_decode` and `~/repos/evil-islands/tools/reg_encode`

## Constraints

- Do not run project-wide builds/tests unrelated to this task.
- Do not rewrite or damage the working Universal Mod install.
- Prefer reversible changes and decoded inspection over blind binary edits.
- If you modify any game/mod file, back it up first and state exactly what changed.
- Focus on understanding the Lua activation path, not on implementing the final AI behavior.

## Desired output

Return a concise technical memo with:

1. a step-by-step explanation of how Universal Mod reaches `main.lua`;
2. exact config keys/sections involved;
3. whether `.0` / no-mod can ever exercise the same helper path or not;
4. the minimal file/config set for a new technical probe mod;
5. the safest next experiment to validate that conclusion.
