# AI Probe Plugin

Minimal EIStarter/addon plugin plus desktop GUI used to prove a safe GUI-to-game bridge.

## What it does

The plugin exports the standard addon entrypoints:

```text
EntryBeforePatch
EntryAfterPatch
AddonMustReloadConfig
GetPluginVersion
GetPluginName
```

Current behavior is now proven end-to-end:

- the GUI listens on TCP `0.0.0.0:8400`; the DLL connects to the GUI server from `ai_probe.cfg`, defaulting to `127.0.0.1:8400` when the config file is absent;
- the DLL sends a `hello` JSON line on connect;
- the DLL listens for GUI messages of the form:
  ```json
  {"type":"send_string","text":"Exec ai_probe_console.txt"}
  ```
- `bridge.log` is initialized by the plugin, then records received GUI messages, queued console jobs, worker-thread key/mouse input, named action sequences, window-thread message delivery, console execution attempts, posted mouse messages, and state-read dumps;
- the GUI can mark one connected session as `assistant` and one connected session as `player`;
- activating either role disables the previous holder of that role, and a single session cannot be both `assistant` and `player`;
- GUI action buttons and VM/plugin hotkeys send named `send_string` actions to the active assistant session; player-target actions require both an active assistant and an active player;
- the primary hotkeys are captured inside the Windows/Wine/VM environment by the plugin while the game/VM has focus: `Ctrl+Alt+P` selects spell hotkey `1` then casts on the selected player portrait, `Ctrl+Alt+O` selects spell hotkey `2` then casts on the selected player portrait, and `Ctrl+Alt+J` follows the selected player portrait;
- the plugin owns hotkey key-down state and sends `key_snapshot` JSON lines on relevant key-down events, for example `{"type":"key_snapshot","trigger":"O","trigger_vk":79,"keys":["CTRL","ALT","O"],"repeat":false}`;
- key-up events are not streamed; if the VM misses a key-up, the plugin lazily expires held hotkey keys older than 3 seconds when the next relevant key-down arrives;
- host-side global keyboard capture via `rdev` remains best-effort only; it works through X11 on Linux and logs a listener startup failure in the GUI on unsupported native Wayland sessions, so it is not the primary Fedora/GNOME Wayland hotkey path;
- the DLL installs a process-global low-level `WH_KEYBOARD_LL` hook on a dedicated plugin thread for VM hotkey snapshots;
- the DLL installs a thread-local `WH_GETMESSAGE` hook on the game window thread once, then keeps it installed for the lifetime of the process;
- GUI `send_string` either runs key/mouse input directly on the bridge worker thread, or queues console work and posts a private `WM_APP + 0x124` execute message to the main game window queue;
- the `WM_APP + 0x124` `WH_GETMESSAGE_REMOVE` path drains queued console jobs on the game window thread;
- console jobs call the console-line executor at `0x005DC620`;
- `mouse_click [left] <client_x> <client_y>` jobs post `WM_MOUSEMOVE`, wait 25 ms, post `WM_LBUTTONDOWN`, wait 25 ms, then post `WM_LBUTTONUP` from the bridge worker thread;
- `mouse_click_input [left] <client_x> <client_y>` jobs map client coordinates with `ClientToScreen`, move the real cursor with `SetCursorPos`, wait 25 ms, send `mouse_event` left down, wait 25 ms, then send left up from the bridge worker thread;
- `cast_first_spell_on_player` and `cast_second_spell_on_player` send a system key press (`1` or `2`) from the bridge worker thread, wait 1 second, then send a system-input click on the first player portrait;
- `cast_first_spell_on_player_2` and `cast_second_spell_on_player_2` do the same but target the second portrait slot;
- `follow_player` and `follow_player_2` still scale the follow-action click from the 1920x1080 reference point, then click the selected portrait after 1 second; all mouse input is sent from the bridge worker thread;
- at 800x600 these currently map to roughly `(19,491)` for follow, `(388,556)` for the first portrait, and `(413,556)` for the second portrait;
- raw console commands sent from the GUI are executing successfully on the game thread;
- sending `read_state` expands to script console jobs that sample `GetX/GetY/GetZ(GetLeader())` and `GetX/GetY/GetZ(GetUnitOfPlayer(0,0))`, dump variables with `Listvar`, then read `ai_probe_state.txt` back from the DLL;
- all bridge events and state-read results are appended to `bridge.log` under the active mod directory and state results are also sent back to the GUI as log events.
This bridge executes raw console lines on the game window thread and can inject client-coordinate left mouse clicks. For script files, send a console line such as `Exec ai_probe_console.txt`; for a built-in state sample, send `read_state`; for a message-queue click, send `mouse_click 320 240`; for world picking / 3D targeting, prefer `mouse_click_input 320 240`. For assistant actions, use the GUI buttons plus the target-portrait dropdown, or send named command strings such as `cast_first_spell_on_player` / `_player_2`, `cast_second_spell_on_player` / `_player_2`, and `follow_player` / `_player_2`.

## Why `WH_GETMESSAGE` instead of subclassing

The plugin already runs inside the game process, so a thread-local message hook is enough:

- no instruction patching;
- no WndProc subclassing of the DirectDraw cooperative-level window;
- custom messages are observed on the game window thread before normal dispatch;
- socket I/O stays on the worker thread, and the hook remains installed instead of being removed at idle so delayed action steps do not race hook reinstall/wakeup;

The game-facing split is:

- worker thread: TCP connect/read/write, `bridge.log`, send key presses and mouse clicks directly, queue console jobs, ensure the `WH_GETMESSAGE` hook is installed for console work, and forward state-read results back to the GUI;
- window-thread hook: `WH_GETMESSAGE`; log `WM_APP + 0x124` traffic to `bridge.log`; execute queued console jobs and read state dumps only from the game window thread.

## Files written or read at runtime

Under the active mod directory, for example `~/Games/ei-starter/mods/.0/`:

```text
ai_probe_plugin.dll
ai_probe.cfg
refresh.bat
bridge.log
```

`ai_probe.cfg` is optional. If it is absent, the DLL connects to `127.0.0.1:8400`. To connect from a Windows VM to the GUI running on the Fedora/libvirt host, use:

```ini
ip=192.168.122.1
port=8400
```

The equivalent one-line form is also accepted:

```ini
server=192.168.122.1:8400
```

`refresh.bat` is optional. Put it next to `ai_probe.cfg` inside the VM/plugin directory, run a host HTTP server from `~/repos/evil-islands/downloads` on port `8000`, then execute the batch file to download `ai_probe_plugin.dll` into that same directory.

For a VM client, allow inbound TCP `8400` on the machine running the GUI. If you use `refresh.bat`, also allow TCP `8000` for the temporary file server. With the default libvirt network:

```bash
sudo firewall-cmd --zone=libvirt --add-port=8400/tcp --add-port=8000/tcp --permanent
sudo firewall-cmd --reload
```

`bridge.log` contains plugin lifecycle, worker-thread networking/queueing, window-thread delivery, console execution attempts, and state-read dumps in chronological order.

## Build prerequisites

The game/addon is 32-bit, so the plugin must be built for 32-bit Windows GNU:

```bash
rustup target add i686-pc-windows-gnu
sudo dnf install mingw32-gcc
```

## Build

Build the plugin DLL:

```bash
./scripts/build-ai-probe-plugin.sh
```

Expected output:

```text
target/i686-pc-windows-gnu/release/ai_probe_plugin.dll
```

For VM/Boxes deployment, also copy the built DLL, sidecar config, and refresh script into the shared downloads staging area alongside the other transfer files:

```bash
cp target/i686-pc-windows-gnu/release/ai_probe_plugin.dll ~/repos/evil-islands/downloads/
printf 'ip=192.168.122.1\nport=8400\n' > ~/repos/evil-islands/downloads/ai_probe.cfg
# downloads/refresh.bat reads ai_probe.cfg and downloads http://<ip>:8000/ai_probe_plugin.dll into its own directory.
```

Build the optional Windows mouse-input blocker helper:

```bash
./scripts/build-mouse-blocker.sh
```

Expected output:

```text
target/i686-pc-windows-gnu/release/mouse-blocker.exe
```

Run it inside the Windows session:

```cmd
mouse-blocker.exe --key g
```

Pressing `G` records an atomic timestamp and the low-level mouse hook swallows mouse input before Windows applications receive it for 5 seconds. Releasing `G` is not required; holding it does not extend the timeout until the key is released and pressed again.

Build the desktop GUI:

```bash
./scripts/build-ai-probe-gui.sh
```

Or run it directly during development:

```bash
cargo run -p ai-probe-gui
```

## Attach to no-mod `.0`

The default target is the existing no-mod entry, not a separate mod:

Preferred smoke-test path:

```bash
./scripts/attach-ai-probe-to-no-mod.sh
```

This copies `ai_probe_plugin.dll` into `~/Games/ei-starter/mods/.0/` and updates the decoded no-mod config so addon loads:

```ini
[DEV]
Plugin=ai_probe_plugin.dll
```

## Run / verify

1. Start the GUI app.
2. Start EIStarter.
3. Launch **bez modów**.
4. Verify the GUI shows a connected client and an incoming `hello` line.
5. With two sessions connected, verify the newest connected session appears at the top of the clients list.
6. Use `Activate assistant` and `Activate player` to assign roles; verify activating one role on a session clears the other role from that session and disables the previous holder of that role.
7. Send a test string from the GUI.
8. Verify the DLL appends that JSON line to:
   ```text
   ~/Games/ei-starter/mods/.0/bridge.log
   ```
9. Send a safe console command from the GUI, for example:
   ```text
   Exec ai_probe_console.txt
   ```
10. Verify `bridge.log` records `queued console jobs ...`, `source=WH_GETMESSAGE_REMOVE ...`, `execute console_line=...`, and `executed console_line=...`.
11. Send a mouse-click request from the GUI:
   ```text
   mouse_click 320 240
   mouse_click_input 320 240
   ```
12. Verify `bridge.log` records either `posted mouse_click messages ...` or `sent mouse_click input ...`.
13. Click the GUI action buttons or focus the game/VM window and press `Ctrl+Alt+P`, `Ctrl+Alt+O`, and `Ctrl+Alt+J`.
14. Verify the GUI log records incoming `key_snapshot` lines and maps `CTRL+ALT+P`, `CTRL+ALT+O`, or `CTRL+ALT+J` to the corresponding action; verify `bridge.log` records `cast_first_spell_on_player`, `cast_first_spell_on_player_2`, `cast_second_spell_on_player`, `cast_second_spell_on_player_2`, `follow_player`, or `follow_player_2` and the queued key/follow/portrait sequence.
15. Verify key-up events do not appear as network lines; after releasing a hotkey or changing focus, wait more than 3 seconds and press another relevant key to confirm stale plugin key state is purged before the next snapshot.
16. Disable the assistant and press a hotkey; verify the GUI log reports that no active assistant is selected.
17. Send a state-read request from the GUI:
   ```text
   read_state
   ```
18. Verify `bridge.log` and the GUI log show a `state_dump ...` line read back from `ai_probe_state.txt`.
19. Confirm the game window remains responsive.

## Observed `read_state` format

A current observed example is:

```json
{"type":"log","text":"state_dump file=\"ai_probe_state.txt\" b.Nsheriff.intro_1q 1 | b.Nsheriff.z9q3_1 1 | b.Smith.intro_1k 1 | b.Nsheriff.z6q2_1 1 | gtime 1.54444 | b.Nsheriff.z3q1_1 1 | b.smith.constr_1 1 | b.Nsheriff.z7q2_1 1 | z.MPGame1 1"}
```

Notes:

- `Listvar 0 ...` dumps the current global/script variable set for player `0`, not only the probe variables we just wrote;
- `gtime` is the clearest directly-readable numeric value in that sample;
- `b.*` entries look like quest/briefing boolean flags;
- `z.*` entries look like zone/global-map related flags, but they are not yet a confirmed “current map name” API.

## Current protocol

GUI -> DLL raw console command:

```json
{"type":"send_string","text":"Exec ai_probe_console.txt"}
```

GUI -> DLL state sample:

```json
{"type":"send_string","text":"read_state"}
```

GUI -> DLL mouse click:

```json
{"type":"send_string","text":"mouse_click 320 240"}
{"type":"send_string","text":"mouse_click_input 320 240"}
```

GUI -> DLL named assistant actions:

```json
{"type":"send_string","text":"cast_first_spell_on_player"}
{"type":"send_string","text":"cast_first_spell_on_player_2"}
{"type":"send_string","text":"cast_second_spell_on_player"}
{"type":"send_string","text":"cast_second_spell_on_player_2"}
{"type":"send_string","text":"follow_player"}
{"type":"send_string","text":"follow_player_2"}
```

DLL -> GUI hello:

```json
{"type":"hello","plugin":"AI Opponent Probe","version":"0.26.0","pid":1234,"mod_path":"C:/..."}
```

DLL -> GUI status examples:

```json
{"type":"log","text":"accepted command: Exec ai_probe_console.txt"}
{"type":"log","text":"state_dump file=\"ai_probe_state.txt\" ..."}
```

## Repo layout touched by this bridge

```text
crates/ai-probe-plugin/
crates/ai-probe-gui/
scripts/build-ai-probe-plugin.sh
scripts/build-ai-probe-gui.sh
```
