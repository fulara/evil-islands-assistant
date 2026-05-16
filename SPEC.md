# Evil Islands AI Companion — specification

## Goal

Build an assistive multiplayer companion for Evil Islands: Curse of the Lost Soul, primarily for Universal Mod multiplayer. The companion is a normal second multiplayer character that follows the player and executes support actions on command, e.g. casting a configured spell on the player after a hotkey.

The first useful milestone is not a general AI. It is a reliable remote pilot for a second game client.

## Decisions

- Primary runtime target: Linux VM or Linux host running the game through Wine/Lutris.
- Fallback target: Windows VM only if Wine blocks input, networking, or memory access.
- Game/mod target: Evil Islands with EIStarter and Universal Mod.
- Companion identity: separate normal multiplayer character.
- Progression: normal leveling and gear progression; no cheated XP/gear required by design.
- Command source: player's game environment captures hotkeys and sends commands to the companion agent.
- Initial mode: get any useful loop working first; prefer simple verified capability over broad behavior.

## Architecture

```text
Linux/macOS host
 ├─ Player environment
 │   ├─ Evil Islands + EIStarter + Universal Mod under Wine/Lutris
 │   └─ Commander agent: captures hotkeys and sends commands
 │
 └─ Companion environment
     ├─ Evil Islands + EIStarter + Universal Mod under Wine/Lutris
     └─ Companion agent: reads state and controls companion client
```

The two environments may be two Linux VMs, two Wine prefixes on one Linux host, or one Linux VM plus one host Wine prefix. The isolation requirement is practical rather than architectural: the companion must be controllable without corrupting the player's input focus.

## Recommended runtime setup

### Preferred: Linux + Lutris/Wine

Universal Mod documents Linux/Wine support through Lutris with EIStarter:

- run EIStarter instead of the game executable;
- add a Wine DLL override: `dinput` = `n,b`;
- for EIStarter 2.0 install `dotnet8` and `vcrun2022` via Winetricks.

This is preferable if stable because it avoids Windows VM maintenance and makes packaging more reproducible for other Linux users.

### Fallback: Windows VM

Use Windows only if one of these fails under Wine:

- EIStarter injection;
- multiplayer direct IP/LAN;
- input automation;
- process memory access;
- stable multi-instance operation.

## Network model

Evil Islands multiplayer supports LAN/direct IP. Master server discovery is not required.

Known ports from the multiplayer FAQ:

- game traffic: `UDP 8888`;
- old master server: `TCP 28006`.

For local development:

```text
Player VM/env:     192.168.56.10
Companion VM/env:  192.168.56.11
Game:              UDP 8888
Agent control:     TCP 38488 or UDP 38488
```

The commander sends high-level commands to the companion agent. It does not send raw input events across machines.

## Agent split

### Commander agent

Runs next to the player's game client.

Responsibilities:

- capture global or in-game hotkeys;
- maintain command connection to companion agent;
- send explicit commands like `follow_toggle`, `stop`, `panic`, `action_slot_1`;
- display minimal status: connected/disconnected, follow enabled, panic enabled.

The commander does not need to inspect the player's process in the first milestone unless follow requires leader position. If the companion agent can read both player positions from the companion process, commander remains simple.

### Companion agent

Runs next to the companion game client.

Responsibilities:

- identify the companion Evil Islands process/window;
- read enough state to know whether actions are safe;
- send input to the companion game client;
- execute commands from commander;
- implement follow loop;
- implement panic stop.

Initial implementation should use a hybrid model:

- memory read for state;
- input automation for actions.

Do not start with a custom headless network client. Reverse-engineering the full multiplayer protocol is deferred.

## MVP commands

```text
G+F  Toggle follow
G+S  Stop / hold position
G+1  Execute configured action slot 1
G+2  Execute configured action slot 2
G+3  Execute configured action slot 3
G+P  Panic: immediately stop bot automation
```

Action slots are user configurable. Example:

```toml
[action.1]
kind = "spell"
slot = 1
target = "leader"

[action.2]
kind = "spell"
slot = 2
target = "leader"

[action.3]
kind = "quick_item"
slot = 1
target = "self"
```

## Companion state machine

```text
Disconnected
Idle
Following
CastingOnLeader
Holding
Panic
DeadOrUnavailable
```

Rules:

- `Panic` suppresses all generated game input until manually cleared.
- `CastingOnLeader` must not be interrupted by follow movement.
- `Following` must rate-limit pathing commands; no input spam.
- `DeadOrUnavailable` does not send action/follow input.
- `Holding` allows manual hotkey actions but no autonomous movement.

## Follow behavior

Config:

```toml
[follow]
near_distance = 2.5
far_distance = 8.0
repath_interval_ms = 700
movement_mode = "manual" # later: match_leader
```

Behavior:

1. Read leader position and companion position.
2. If distance <= `near_distance`, do nothing.
3. If distance >= `far_distance`, issue movement toward leader or near leader.
4. Do not issue movement more often than `repath_interval_ms`.
5. Do not move while casting.
6. If direct leader position cannot be read, fall back to coarse input/manual mode rather than pretending follow is reliable.

## Movement mode matching

Deferred but designed in:

```toml
[follow]
movement_mode = "match_leader" # run/walk/sneak/crawl
```

Expected mapping:

- leader run -> companion run;
- leader walk -> companion walk;
- leader sneak -> companion sneak;
- leader crawl -> companion crawl.

Universal Mod community Lua definitions expose unit pose concepts such as crawl/stand/run/rest, which suggests this is feasible after process state is mapped.

## Support action behavior

For `action_slot_n` targeting `leader`:

1. Stop autonomous follow input.
2. Select configured spell/quick slot in companion client.
3. Target leader.
4. Wait until cast/action completes or times out.
5. Return to previous mode unless panic/stop was requested.

Open implementation question: target leader by memory-derived screen coordinates, engine-level command, or selected unit state. This is the main technical risk for reliable support spells.

## Combat behavior roadmap

Combat is explicitly not MVP. It should be added only after follow and manual support actions are reliable.

Order:

1. Manual support spell on leader.
2. Auto-heal leader below configured HP threshold.
3. Auto-buff leader on command.
4. Attack leader's target on command.
5. Maintain range / disengage rules.
6. Full behavior tree.

Combat requires additional state:

- leader target;
- visible hostile units;
- range and line of sight;
- companion weapon/spell readiness;
- friendly-fire safety.

## EIStarter addon plugin research

`gipat-ru/plugin-for-addon` is an MIT-licensed example plugin for `addon.dll`, not EIStarter/addon source code.

Confirmed plugin contract:

- build a 32-bit Windows DLL;
- add it to a mod's `config.reg` under:
  ```ini
  [DEV]
  Plugin=plugin.dll
  ```
- export cdecl functions:
  ```c++
  int EntryBeforePatch(const char *modPath);
  int EntryAfterPatch(const char *modPath);
  const char *GetPluginVersion();
  const char *GetPluginName();
  ```
- `EntryBeforePatch` runs before addon.dll applies its patches; `EntryAfterPatch` runs after.

The example includes helpers for:

- writing bytes to fixed game addresses;
- replacing calls/jumps;
- creating trampolines;
- installing function hooks;
- installing arbitrary code hooks with register context capture.

This means EIStarter gives us a realistic in-process integration path, but not a high-level player-position API. A custom plugin can read positions if we discover either:

1. stable in-memory structures for live units, or
2. game functions that receive unit/object pointers and can be hooked.

Addon changelog confirms useful script-level functions exist, including `GetPlayerOfUnit(unit)`, `NearestUnit(x, y, r, flags)`, `UnitsNearPoint(x, y, r, flags)`, and `DistancePointPoint(x1, y1, x2, y2)`. It does not document a direct `GetUnitPosition` function. Existing `.mob` data stores object `location` as a `Float3`, so live objects almost certainly have position data in memory, but the runtime offset still needs discovery.

Observed no-mod probe result:

- a Rust addon plugin loads successfully through `.0/config.reg` with `[DEV] Plugin=ai_probe_plugin.dll`;
- the plugin runs inside `X:\Games\ei-starter\Engine\game.exe`, not the original GOG launcher path;
- `game.exe` is based at `0x400000`, so hard-coded 32-bit code addresses from addon examples are meaningful in this environment;
- startup and delayed probes at +5s, +20s, and +40s show the `AllowScriptsInMainMenu` patch changing as expected;
- the specific gameplay-oriented Lua patch sites probed so far (`LuaGetPerkPrice`, `LuaGetModifiedDamage`, `LuaRecalcUnitStats`, `LuaRegenerateHpAndMp`, `LuaCalcRunningManaCost`, `LuaCalcAttackParams`) did not change under `.0` / no-mod even after entering a map and waiting.

Current interpretation: plugin loading is proven, but the no-mod path does not yet demonstrate that the higher-level Lua gameplay replacement layer used by Universal Mod is active. The next research step is to reverse-engineer how Universal Mod activates and uses its `main.lua` / `lua/*.lua` path, then derive the minimal technical mod needed to exercise `GetPlayerOfUnit`-style helpers without dragging in the full gameplay rebalance.


## Network protocol research

`ei-projects/eimaster` implements only the master-server discovery protocol, not the in-game UDP gameplay protocol.

Confirmed master-server details:

- game server publishes `EIGameInfo` via UDP to the master server;
- clients request server list via TCP;
- default historical master port is around `28004`/`28006` depending on implementation/docs;
- actual game traffic uses UDP `8888`;
- master-server payload contains lobby metadata only:
  - client id;
  - master token;
  - server name;
  - quest name;
  - player count;
  - max player count;
  - password flag;
  - allod index;
  - optional player names.

Therefore `eimaster` does not expose live positions or movement packets.

Useful adjacent finding: `koteyur/eiproxy` proxies actual Evil Islands UDP game traffic on `127.0.0.1:8888`, but treats payloads as opaque bytes. That makes it a good starting point for packet capture/replay tooling, not a decoded position source.

Packet-sniffing route:

1. Run host/client through a local UDP proxy around port `8888`.
2. Log timestamped packet direction, sizes, and hex payloads.
3. Perform controlled actions:
   - idle baseline;
   - one short click north/east/west/south;
   - repeated movement to known points;
   - cast spell / select target.
4. Diff payloads and search for changing little-endian floats/ints correlated with position.

Risk: position may be delta-compressed, quantized, encrypted/obfuscated, or only sent as commands rather than absolute world coordinates. Network sniffing is attractive because it avoids process memory reads, but it may still require protocol reverse engineering and may not identify “leader” as cleanly as in-process addon hooks.
 
 ## Overlay route
 
 The overlay path is a good parallel fallback while EIStarter/Lua reverse engineering runs, because it does not require decoded game memory on day one.
 
 Model:
 
 ```text
 Commander hotkey -> local control protocol -> companion-side overlay/input agent -> companion game window
 ```
 
 The overlay is not an in-game UI. It is an external always-on-top control/status window next to the companion client. It owns automation state and sends Wine/X11/Windows input to the companion game window.
 
 What it can prove early:
 
 - global hotkey capture works outside Evil Islands;
 - companion window discovery/focus works;
 - generated keyboard/mouse input reaches the right client;
 - action slots can be selected;
 - panic/disable state is reliable;
 - two local clients or two VMs can be controlled without stealing the player's input.
 
 What it cannot solve by itself:
 
 - robust follow needs leader and companion positions;
 - robust targeted spells need either target selection, screen-space projection, or an engine/memory/Lua path;
 - OCR/image recognition can be used as a last resort, but should not be the primary state source unless in-process routes fail.
 
 First overlay spike:
 
 1. Launch two clients or one client plus a dummy target window.
 2. Bind commander hotkeys `G+1`, `G+S`, `G+P`.
 3. Send commands over localhost/TCP to the companion-side process.
 4. Companion-side process focuses only the configured window and sends deterministic test input.
 5. `G+P` must stop all queued and future generated input immediately.
 
 If this works, it becomes the skeleton for the final companion even if the state source later becomes Lua, memory, or packet-derived.
 

## Technical spikes
These must be validated before implementation hardens around any approach.

### Spike 1: Wine/Universal Mod launch

Success criteria:

- Evil Islands starts via EIStarter under Lutris/Wine;
- Universal Mod is active;
- one multiplayer session can be hosted.

### Spike 2: two environments connect

Success criteria:

- player environment hosts multiplayer;
- companion environment joins by direct IP/LAN;
- both characters appear in the same zone.

### Spike 3: companion input control

Success criteria:

- companion agent can send a movement click/key to the companion client;
- agent can select spell slots `1..8`;
- overlay/input agent can capture hotkeys and route commands without interfering with the player client;
- panic immediately stops further generated input.

### Spike 4: memory state read

Success criteria:

- companion agent can identify own unit;
- companion agent can identify leader unit;
- positions change when characters move;
- dead/moving/casting-relevant state is detectable or consciously deferred.

### Spike 5: target leader action

Success criteria:

- configured spell slot can be used on the leader repeatedly;
- targeting does not require fragile manual camera positioning, or the fragility is documented and bounded.

## Packaging target

Long-term public use should ship profiles because memory offsets may vary by game/mod version.

```text
companion-agent
commander-agent
config.toml
profiles/
  universal-mod-wine.toml
  universal-mod-windows.toml
  gog-vanilla-wine.toml
```

Prefer signature scanning over hardcoded addresses if feasible.

## Current open questions

- Can two Wine prefixes on one Linux host run two Evil Islands clients reliably, or are two VMs cleaner?
- Does input automation work with Wine + DirectInput for this game?
- Can an external overlay/input agent reliably control only the companion client without focus stealing or mouse-coordinate scaling bugs?
- Can leader and companion positions be read from the companion process alone?
- Is there an EIStarter/Lua or addon-level function for issuing movement/cast commands, avoiding simulated input?
- Which Evil Islands version should become the first supported profile?

## Polish localization target

Preferred legal setup for Polish audio/text:

1. Install the GOG version in Russian, not English.
2. Copy `res` and `movies` from an owned Polish release into the installed game.
3. Apply the camera registry fix if needed.
4. Use EIStarter/Universal Mod on top of that installation.

Community notes indicate that replacing `res` and `movies` over the English GOG build can leave some Polish voices broken, while the Russian GOG build is a better base for the Polish assets.

## Source notes

- Universal Mod README documents EIStarter, Linux/Lutris setup, `dinput` override, and dependencies.
- Evil Islands multiplayer FAQ documents LAN/direct IP multiplayer and `UDP 8888`.
- Community Lua files in Universal Mod demonstrate process memory wrappers for units, stats, spells, pose, movement/death flags, and spell slots/effects.
