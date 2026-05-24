# AI Probe Agent

Default automation flow is now external to the Evil Islands process:

1. Run `ai-probe-gui` on the host.
2. Run `ai-probe-agent.exe` inside the Windows/Wine/VM session.
3. Mark one connected client as the player input source and select one active agent client in the GUI.
4. Configure manual or automatic support actions.

The old `ai_probe_plugin.dll` remains in the repository for research, but it is no longer the default runtime for HP telemetry or action execution.

## Agent behavior

`ai-probe-agent.exe`:

- connects to the GUI TCP/JSONL server, default `127.0.0.1:8400`;
- sends a `hello` JSON line with client name, version, and process id;
- reads GUI commands of the form:
  ```json
  {"type":"send_string","text":"cast_spell_on_player hotkey=3"}
  ```
- finds a visible Evil Islands top-level window:
  - first by optional `--window-title <substring>`;
  - otherwise by fallback title scan containing both `evil` and `islands`, case-insensitive;
  - when not found, scans again every 10 seconds by default;
- validates the client resolution before capture or input;
- loads HP layout profiles from TOML files in `--profile-dir`, default `profiles`;
- supports HP/MP layouts for `1024x768` and `1920x1080` only;
- reports `unsupported_resolution` HP telemetry and refuses actions if the window or resolution is uncertain;
- captures deterministic HP and MP pixels from configured party bar regions and sends `hp_status` JSON lines;
  `player_marker` telemetry is derived from a yellow marker above the tracked player;
  the marker distance is normalized to `0..1` against the maximum possible center-to-edge radius of the client area;
- executes spell/follow actions externally with foregrounding, key input, and client-coordinate portrait clicks;
- captures VM-side keyboard leader modes before Evil Islands sees them:
  - `B` is an assistant-input leader; while held, key down/up events from the GUI-marked player client are sent to the GUI as `assistant_key_event` JSON, swallowed locally, then forwarded by the GUI to the active agent for system-level injection;
  - while `B` is held, mouse movement is mirrored to the active agent as `assistant_mouse_event` JSON without being swallowed locally, and mouse button down/up events are swallowed locally and forwarded to the active agent for replay;
  - `N` is the GUI-action leader replacing the old host `Ctrl+Alt` chords;
  - default action chords are `N+1` cast spell 1, `N+2` cast spell 2, `N+3` cast spell 3, `N+4` cast spell 4, and `N+F` follow;
- logs each operational event to both terminal and a text file.

## Agent CLI

```cmd
ai-probe-agent.exe ^
  --server 127.0.0.1:8400 ^
  --window-title "Evil Islands" ^
  --window-scan-interval-seconds 10 ^
  --hp-interval-ms 500 ^
  --log-file ai-probe-agent.log ^
  --profile-dir profiles
```

All options are optional. Defaults:

- `--server 127.0.0.1:8400`
- fallback window title scan for visible titles containing both `evil` and `islands`
- `--window-scan-interval-seconds 10`
- `--hp-interval-ms 500`
- `--log-file ai-probe-agent.log` in the current working directory
- `--profile-dir profiles`; if the directory is absent or contains no TOML files, the agent falls back to built-in 1024x768 and 1920x1080 layouts

`B` and `N` are captured by the Windows low-level keyboard hook. The physical leader keys and recognized chord keys are swallowed in the VM, so they are not delivered to Evil Islands. `B+...` key events are routed VM agent -> GUI -> active agent only when they originate from the client marked as the player input source. While `B` is held, mouse movement is mirrored to the active agent without being swallowed locally, and mouse button events are routed VM agent -> GUI -> active agent while being swallowed on the player side. The active agent injects replayed key and mouse events while the hooks ignore injected input to prevent recursion.

Profile TOML files use the checked-in format under `profiles/`. The agent reads `[screen]`, `[players.player_1.hp_bar]` / `[players.player_2.hp_bar]`, and `[players.player_1.secondary_bar]` / `[players.player_2.secondary_bar]` for MP.

## Supported action commands

The GUI sends `send_string` commands to the active agent client. Supported commands:

```text
cast_spell_on_player hotkey=1
cast_spell_on_player hotkey=2
cast_spell_on_player hotkey=3
cast_spell_on_player hotkey=4
cast_spell_on_player_2 hotkey=1
cast_spell_on_player_2 hotkey=2
cast_spell_on_player_2 hotkey=3
cast_spell_on_player_2 hotkey=4
cast_first_spell_on_player
cast_first_spell_on_player_2
cast_second_spell_on_player
cast_second_spell_on_player_2
follow_player
follow_player_2
click_center
```

Invalid hotkeys and unsupported commands fail closed and are logged.
Action sequences do not include an artificial 1-second delay; spell/follow steps execute back-to-back with only the low-level key/cursor settle timings.

## Build

Build the Windows agent:

```bash
./scripts/build-ai-probe-agent.sh
```

Default target is `x86_64-pc-windows-gnu`. Override only if you explicitly need a 32-bit Windows agent:
```bash
AI_PROBE_AGENT_TARGET=i686-pc-windows-gnu ./scripts/build-ai-probe-agent.sh
```

Expected output:

```text
target/<target>/release/ai-probe-agent.exe
```

Build the desktop GUI:

```bash
./scripts/build-ai-probe-gui.sh
```

Or run it during development:

```bash
cargo run -p ai-probe-gui
```

## Runtime verification

1. Start the GUI on the host.
2. Start `ai-probe-agent.exe` in a terminal inside the Windows/Wine/VM session.
3. Confirm terminal and `ai-probe-agent.log` both show startup config and GUI connection.
4. Confirm the GUI sees one connected agent client.
5. Mark the game/player VM client as `player input source` in the clients panel and mark the assistant VM client as `active agent`.
6. Press/release `B` on the player input source with Evil Islands focused and confirm no literal `b` reaches the game.
7. Press `B+1` on the player input source and confirm the GUI logs assistant key down/up for `1`, forwards them to the active agent, and the active agent injects `1` without leaking the physical `B`/`1` events to the original focused game window.
8. Move the mouse while holding `B` on the player input source and confirm the GUI logs `assistant_mouse_event` movement, the source cursor still moves locally, and the active agent mirrors the movement.
9. Click while holding `B` on the player input source and confirm the GUI logs button down/up, the click is swallowed on the player side, and only the active agent copy receives the click.
10. Press `B+1` on a client not marked as player and confirm the GUI logs it as ignored and does not forward it.
11. Press `N+2` on the player input source and confirm the GUI logs `key_snapshot N+2`, sends `cast_spell_on_player[_2] hotkey=2` to the active agent, and neither `n` nor `2` reaches the game.
12. Launch Evil Islands and confirm the agent logs the selected window and supported layout.
13. Confirm wrong/missing resolution produces loud `UNSUPPORTED GAME RESOLUTION ... expected=1024x768 or 1920x1080` logs and unknown HP/MP telemetry.
14. Confirm HP/MP telemetry is known on supported 1024x768 and 1920x1080 screens and the GUI shows both values for player 1 and player 2.
15. Confirm tracked-player marker telemetry is known when the yellow marker is visible near gameplay center.
16. Confirm enabled GUI actions cast on the configured portrait and disabled actions do nothing.
17. Confirm the optional “minimum player 1 MP % before cast” gate blocks casts below threshold and allows them above threshold.
18. Close/reopen or rename the game window and confirm the agent fails closed until rediscovery.

## Legacy plugin flow

`ai_probe_plugin.dll` is deprecated for normal automation. The plugin scripts remain for research only:

- `scripts/build-ai-probe-plugin.sh`
- `scripts/attach-ai-probe-to-no-mod.sh`
- `scripts/attach-ai-probe-to-universal-mod.sh`
- `scripts/detach-ai-probe-from-no-mod.sh`
- `scripts/install-ai-probe-mod.sh`

Use the plugin only when researching addon exports, console execution, or in-process hooks. The default HP/action flow is `ai-probe-gui` plus `ai-probe-agent.exe`.
