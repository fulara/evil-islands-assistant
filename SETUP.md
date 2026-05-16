# Setup checklist: GOG RU + Polish localization + Universal Mod

## Phase 1: base game under Wine/Lutris

Goal: launch unmodded Evil Islands before adding EIStarter or Universal Mod.

1. Create a fresh Lutris/Wine prefix for Evil Islands.
2. Install the GOG Russian version into that prefix.
3. Launch the game once before patching/localizing.
4. Confirm the game reaches the main menu.
5. Close the game.

Do not install Universal Mod until the base game launches.

## Phase 2: Polish localization

Goal: verify Polish text/audio on the GOG RU installation.

1. Back up the original installed directories:
   - `res`
   - `movies`
2. Copy the Polish localization `res` and `movies` directories over the installed game directories.
3. If the localization package includes a camera registry fix such as `ei_fulleye.reg`, import it into the same Wine prefix with Wine regedit.
4. Launch the game again.
5. Verify:
   - main menu text is Polish;
   - intro/movie audio behaves correctly;
   - new game / first dialogue has Polish voices;
   - camera movement works.

If voices are missing, re-check that the base install was the Russian GOG version, not English.

## Phase 3: EIStarter

Goal: launch the localized game through EIStarter.

1. Install or extract EIStarter into a stable directory.
2. If using EIStarter 2.0, install Wine dependencies in the same prefix:
   - `dotnet8`
   - `vcrun2022`
3. In Lutris, set the executable to `EIStarter.exe` instead of the game executable.
4. Add Wine DLL override:
   - key: `dinput`
   - value: `n,b`
5. Launch EIStarter.
6. Start the game from EIStarter with no gameplay mod selected, if possible.
7. Confirm the localized game still reaches the menu.


### EIStarter 2.0 detailed install notes

Download EIStarter 2.0 archive from the Universal Mod README link:

```text
https://allods.gipat.ru/files/ei/soft/eistarter_obt_1.7z
```

Installation model:

1. Extract the `.7z` archive into a stable directory, for example:
   ```text
   ~/Games/ei-starter-2/
   ```
2. Do not overwrite the working GOG game directory yet.
3. In the same Wine prefix that runs the game, install EIStarter 2.0 dependencies:
   ```text
   export WINEPREFIX=\"/path/to/working/prefix\"
   winetricks dotnet8 vcrun2022
   ```
4. In Lutris, keep the runner as system Wine and keep Wine virtual desktop enabled.
5. In Lutris, add DLL override:
   ```text
   dinput = n,b
   ```
6. Temporarily set Lutris executable to:
   ```text
   ~/Games/ei-starter-2/EIStarter.exe
   ```
7. Launch EIStarter and configure it to point at the existing Evil Islands installation if it asks for the game directory.
8. First launch without Universal Mod if possible. Confirm the localized game still starts.

If EIStarter 2.0 fails because of .NET under Wine, try installing dependencies again in the exact same prefix and verify Lutris did not silently switch back to UMU/Proton.

### Troubleshooting EIStarter exits immediately

If Lutris reports EIStarter exits immediately with code like `65280`, run it once from a terminal in the exact same Wine prefix to get the real error:

```text
export WINEPREFIX=\"/path/to/working/prefix\"
wine \"$HOME/Games/ei-starter-2/EIStarter.exe\"
```

Known fixes to try first:

1. Rename the EIStarter directory to avoid spaces, e.g.:
   ```text
   ~/Games/ei-starter-2/
   ```
2. Disable GameMode for this Lutris entry while debugging.
3. Reinstall EIStarter dependencies into the exact same prefix:
   ```text
   export WINEPREFIX=\"/path/to/working/prefix\"
   winetricks dotnet8 vcrun2022
   ```
4. Confirm Lutris still uses system Wine and did not switch back to UMU/Proton.

If terminal output says:

```text
Library libgcc_s_dw2-1.dll ... wine-mono ... libmono-2.0-x86.dll not found
mscoree:load_mono Could not load Mono into this process
```

Fedora's Wine Mono package/runtime is broken or incomplete for this prefix. EIStarter 2.0 is .NET-based, so fix .NET before debugging EIStarter itself.

Try, in order:

1. Reinstall Fedora Wine Mono packages:
   ```text
   sudo dnf reinstall wine-mono
   ```
2. Re-run EIStarter. If it still fails, install native .NET into the same prefix:
   ```text
   export WINEPREFIX=\"/path/to/working/prefix\"
   winetricks remove_mono
   winetricks -q dotnet48
   winetricks -q vcrun2022
   ```
3. If dotnet48 does not satisfy EIStarter 2.0, install the documented newer runtime:
   ```text
   export WINEPREFIX=\"/path/to/working/prefix\"
   winetricks -q dotnet8
   winetricks -q vcrun2022
   ```

Preserve a copy of the already-working base-game prefix before changing .NET/Mono.

EIStarter 2.0 UI may need Wine virtual desktop disabled. If Play/injection later needs correct game mouse mapping, switch virtual desktop back on after EIStarter configuration.

If EIStarter reaches Play but reports an `addon.dll` error:

1. A path like `Mods\\.0\\addon.dll` means EIStarter is trying to run the default/empty selected mod entry. Select a real mod entry or bypass EIStarter for vanilla testing.
2. A path like `Mods\\New Features\\addon.dll` means the selected mod folder exists, but does not contain `addon.dll`.
3. Verify the Wine DLL override is enabled for the prefix:
   ```text
   dinput = n,b
   ```
4. Confirm that `addon.dll` exists in the selected mod directory. If EIStarter's root directory has `addon.dll` but the selected mod does not, copy it into the selected mod folder and retry:
   ```text
   cp \"$HOME/Games/ei-starter/addon.dll\" \"$HOME/Games/ei-starter/Mods/New Features/addon.dll\"
   ```
5. Confirm EIStarter points at the real game install directory, not the Wine prefix root or the old Lutris setup directory.
6. Try launching Play with Wine virtual desktop disabled first, because EIStarter UI is unstable with virtual desktop in this setup.
7. If injection fails only when launched from Lutris, run EIStarter from terminal with the same prefix and inspect the full addon error.

Observed setup-specific registry fixes:

EIStarter applies the `NivalRegistry` patch, so the game reads settings from:

```text
HKCU\Software\Gipat.Ru\EI_Starter\EvilIslands
```

instead of:

```text
HKCU\Software\Nival Interactive\EvilIslands
```

The Gipat branch had diverged from the working original branch. Notably, `General Settings` had bad-looking values for the current setup (`Video=0`, `Audio=0`, `TextureQuality=2`, `VideoColorDepthInBits=16`, lower-case setting names), while the original GOG shortcut renders correctly with `Video=1`, `Audio=1`, `TextureQuality=1`, `VideoColorDepthInBits=32`.

A backup was created:

```text
/Games/evil-islands/user.reg.before-sync-gipat-from-nival
```

Then the whole working original game registry branch was copied over the EIStarter branch:

```text
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg delete 'HKCU\Software\Gipat.Ru\EI_Starter\EvilIslands' /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg copy 'HKCU\Software\Nival Interactive\EvilIslands' 'HKCU\Software\Gipat.Ru\EI_Starter\EvilIslands' /s /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\Software\Gipat.Ru\EI_Starter' /v path /d 'X:\Games\ei-starter\' /f
```

Verified key values after sync, then adjusted CD path to avoid the GOG no-CD prompt:

```text
HKCU\Software\Gipat.Ru\EI_Starter\path=X:\Games\ei-starter\
CD-ROM PATH=C:\GOG Games\Evil Islands\
RESOURCES PATH=C:\GOG Games\Evil Islands\res\
SUPPORT PATH=C:\GOG Games\Evil Islands\unins000.exe
WORK PATH=C:\GOG Games\Evil Islands\
Video=1
Audio=1
TextureQuality=1
VideoColorDepthInBits=0x20
VideoResolution=1024x768
```

CD path adjustment command:

```text
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\Software\Gipat.Ru\EI_Starter\EvilIslands\Path Settings' /v 'CD-ROM PATH' /d 'C:\GOG Games\Evil Islands\' /f
```


Another observed setup-specific fix:

If the game launched by EIStarter asks for `CD 2`, the problem is not necessarily `CD-ROM PATH=.\\` itself. The more likely cause is that EIStarter's patched registry branch `HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands` is missing `Game Specific Settings`, so after the `NivalRegistry` patch the game no longer sees the fake/no-CD disc labels from the original GOG registry branch.

Known-good fix applied:

```text
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands\\Game Specific Settings' /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands\\Game Specific Settings' /v 'Autosave' /t REG_DWORD /d 1 /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands\\Game Specific Settings' /v 'CD1 Label' /d 'EICD1' /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands\\Game Specific Settings' /v 'CD2 Label' /d 'EICD1' /f
WINEPREFIX=/home/aleksander/Games/evil-islands wine reg add 'HKCU\\Software\\Gipat.Ru\\EI_Starter\\EvilIslands\\Game Specific Settings' /v 'CD3 Label' /d 'EICD1' /f
```

Observed compatibility issue with Universal Mod on the current Polish-localized install:

- `mods/Universal-Mod/addon.log` shows `Patch WideScreen was applied successfully` on every run.
- The same log shows `MenuSingleDisable was applied successfully`, confirming this mod actively changes main-menu behavior.
- Universal Mod's `config.reg` remaps many core resources under `[RES]`, including `textures.res`, `t_interface.res`, HD Lands texture packs, `database*.res`, `texts*.res`, and `outro.res`.
- `mods/Universal-Mod/res/lang/` contains only `texts-eng.res`, `texts-fra.res`, `texts-kor.res`, `textslmp-eng.res`, `textslmp-fra.res`, `textslmp-kor.res` — no Polish language pack.
- `starter.config` had `language=pl`.

Conclusion: the blue main menu is more likely an EIStarter/Universal Mod resource override problem than a Wine graphics problem. Language may still affect text resources, but it is not the primary suspect if the menu text itself renders and only the menu background/assets are blue.

Follow-up isolation results:

- Temporarily disabling `hdlands/hdtexres/t_interface.res` did not change the blue menu.
- Temporarily disabling the whole `hdlands` directory did not change the blue menu.

Conclusion after those tests: the failure is probably not the HD Lands texture pack alone.

Follow-up result:

- The same blue menu happens with no mod / `.0`, with `Starter New Features`, and with `Universal-Mod`.
- Launching the original GOG shortcut `Запустить Evil Islands.lnk` works and renders the menu normally.
- In `mods/.0/addon.log`, EIStarter/addon applies many base patches even with no mod selected. Important signal: several `PatchVerify` warnings report missing original chunks, e.g. `OrigChunk ... is missing`.

Conclusion after that split: this is not Universal Mod-specific. It is EIStarter/addon injection/patch compatibility, or the way EIStarter launches the game, against the current GOG RU + Polish-localized install. The original game itself is still healthy.

Final EIStarter isolation results:

1. `Engine/game.exe` launched directly with `addon run` still asked for the CD, so this direct CLI path is not currently equivalent to EIStarter UI launch.
2. `addon.bat run` through Wine `cmd /c` failed with a syntax error; do not treat that as game evidence, because `addon.bat` is a hybrid batch/WSF script and Wine's `cmd` may parse it differently.
3. Important file comparison:
   ```text
   /home/aleksander/Games/ei-starter/Engine/game.exe
     size=3825725 sha256=8ed3f9a500d84d82...
   /home/aleksander/Games/evil-islands/drive_c/GOG Games/Evil Islands/game.exe
     size=3825725 sha256=b871d70d3876b2a5...
   ```
4. A backup was created:
   ```text
   /home/aleksander/Games/ei-starter/Engine/game.exe.before-gog-test
   ```
5. Reversible test performed: the GOG-installed `game.exe` was copied over EIStarter's `Engine/game.exe` and EIStarter was launched with no mod / `.0`.
6. Result: still blue menu.
7. The original EIStarter `Engine/game.exe` was restored from `game.exe.before-gog-test`.

Conclusion: the bundled EIStarter engine executable is not the sole incompatible piece. The blue menu is caused by EIStarter/addon patching/injection itself on this install, or by an interaction between those patches and this GOG RU + Polish-localized resource set.

Practical decision: do not block the AI companion project on EIStarter/Universal Mod. Use the working vanilla Polish GOG launch for the first multiplayer/automation spike. Keep EIStarter/Universal Mod as a separate compatibility task requiring either an EIStarter-known-good game build or an older/newer addon package.
If EIStarter starts but terminates with:

```text
Framework Version: v4.0.30319
internal error in the .NET Runtime ... exit code 80131506
```

then the program reached the .NET runtime, but the runtime is crashing. Treat this as a Wine/.NET prefix problem, not an EIStarter configuration problem.

Next attempt should use native .NET Framework 4.8, because `v4.0.30319` indicates the .NET Framework 4.x CLR path:

```text
export WINEPREFIX=\"/path/to/working/prefix\"
winetricks remove_mono
winetricks -q dotnet48
winetricks -q vcrun2022
wineboot -u
wine /path/to/EIStarter.exe
```

If this fails, create a separate throwaway EIStarter test prefix, install only `dotnet48` + `vcrun2022`, and launch EIStarter there. Do not keep mutating the known-good base-game prefix indefinitely.


## AI probe plugin notes

Repository-side tooling now exists in `~/repos/evil-islands`:

- `scripts/build-ai-probe-plugin.sh`
- `scripts/attach-ai-probe-to-no-mod.sh`
- `scripts/detach-ai-probe-from-no-mod.sh`
- `scripts/attach-ai-probe-to-universal-mod.sh`

Current preferred smoke-test path is **no mod** / `.0`, not Universal Mod.

Key confirmed behaviors:

- attaching `[DEV] Plugin=ai_probe_plugin.dll` to `mods/.0/config.reg` works;
- the Rust plugin is loaded by addon inside `X:\Games\ei-starter\Engine\game.exe`;
- the plugin can log before/after addon patch application and delayed samples at +5s, +20s, and +40s;
- the no-mod probe does not, so far, show changes at the specific gameplay Lua patch sites borrowed from Universal Mod.

Operational gotcha discovered during testing:

- if a previous `game.exe` instance is still alive, it keeps `UDP 8888` bound and multiplayer hosting can fail or behave strangely even though EIStarter starts fine.
- check with:
  ```text
  ss -lunp 'sport = :8888'
  ```
- if needed, kill the stale game process or stop the prefix:
  ```text
  kill <pid>
  WINEPREFIX="$HOME/Games/evil-islands" wineserver -k
  ```

Current conclusion of the no-mod probe:

- plugin loading is proven;
- code-address probing in `game.exe` is viable;
- startup patching is visible;
- the remaining open question is not “can we inject code?” but “how does Universal Mod activate its Lua gameplay layer?”

Next reverse-engineering step should focus on Universal Mod itself:

1. decode and inspect `Universal-Mod/config.reg`;
2. identify which config entries cause addon to load and execute `main.lua` / `lua/default.lua`;
3. determine whether Lua gameplay replacement is gated by config sections, map type, script command activation, or a specific addon patch path;
4. derive the minimal technical mod that enables `GetPlayerOfUnit`-class helpers without depending on Universal Mod gameplay changes.
During Winetricks .NET installation, a Wine dialog like:

```text
rundll32.exe - This application could not be started.
```

means the .NET install path is likely failing in that prefix. Click `No`, let the terminal return, then test EIStarter once. If EIStarter still fails, stop mutating the working prefix and switch to a throwaway EIStarter test prefix.

### EIStarter 1.046 fallback

Universal Mod lists Starter 1.046 as deprecated and warns that some features are not supported, but it is a valid fallback when EIStarter 2.0/.NET is blocked under Wine.

Source facts:

- EIStarter/Add-On 1.046 installs into a separate directory.
- It does not modify original game files or registry settings.
- It supports Russian and English game versions.
- It supports multiple mods and selecting a mod with one click.
- Version 1.045 added GOG compatibility.
- Version 1.046.1 added support for using `addon.dll` from the mod folder.

Download listed by Universal Mod:

```text
https://allods.gipat.ru/files/ei/soft/setup%20addon%20v.1.046.0.exe
```

Use it if EIStarter 2.0 cannot be made to run. Expect possible missing Universal Mod features.
## Phase 4: Universal Mod

Goal: run Polish-localized Evil Islands with Universal Mod.

1. Download the latest Universal Mod release.
2. Copy `Universal-Mod` into EIStarter's `Mods` directory.
3. Launch EIStarter.
4. Select `Universal-Mod`.
5. Start the game.
6. Verify:
   - Universal Mod loads;
   - Polish text/audio still works enough to play;
   - multiplayer menu opens.

## Phase 5: first multiplayer spike

Goal: prove the future companion architecture can work.

1. Freeze this working prefix/VM as the baseline.
2. Duplicate it for the companion environment.
3. Start player environment and host a multiplayer game.
4. Start companion environment and join by LAN/direct IP.
5. Confirm both characters appear in the same multiplayer zone.

Known game network port:

```text
UDP 8888
```

## Current working baseline

This is the first known-good setup from the live setup session.

```text
Game source: GOG RU offline backup installer, not GOG Galaxy installer
Polish localization source/package: downloaded community Polish package, applied over GOG RU
Runner: Lutris using system Wine
Avoided runner: UMU / GE-Proton / pressure-vessel, because it produced Mesa/GLX `wrong ELF class` failures
Display mode: Wine virtual desktop enabled
Virtual desktop resolution: 1024x768
Mouse mapping: works correctly with Wine virtual desktop
Game fullscreen/native scaling: not fixed yet; stable virtual desktop is the baseline
Polish text: works after locale/font fix
Polish font/diacritics fix: resolved during setup; preserve same prefix/settings
Base game launch: yes
Does Polish text work: yes
Does Polish voices work: not recorded yet
Does EIStarter launch: not tested yet
Does Universal Mod launch: not tested yet
Does multiplayer menu open: not tested yet
```

Important setup lessons:

- Use the real GOG offline backup installer. `GOG_Galaxy_Evil_Islands.exe` is not the game installer and cannot be unpacked by `innoextract`.
- Use system Wine in Lutris for the base game.
- Do not use UMU/GE-Proton for the base game until explicitly retested.
- Keep `Emulate a virtual desktop` enabled in `winecfg`; without it, the game can render in only part of the screen while mouse coordinates map to the full screen.
- Stable windowed/virtual-desktop behavior is preferable to native fullscreen for the companion project.
- Keep the current working prefix as the baseline before installing EIStarter/Universal Mod.

## Information to record for next phases

Record these before changing anything else:

```text
Wine version:
Lutris version:
Prefix path:
Install path:
Locale/font fix details:
Polish localization package path:
EIStarter version:
Universal Mod release/branch:
Do Polish voices work:
Does EIStarter launch:
Does Universal Mod launch:
Does multiplayer menu open:
```

## Troubleshooting: Lutris release-assets timeout

If Lutris fails with:

```text
HTTPSConnectionPool(host='release-assets.githubusercontent.com', port=443): Read timed out
```

this usually means Lutris timed out while downloading a runner/runtime from GitHub, not that Evil Islands itself is broken.

Recommended order:

1. Retry the same operation once; GitHub release asset timeouts are often transient.
2. Start Lutris from a terminal so the full failing URL is visible:
   ```text
   lutris -d
   ```
3. If the failing download is a Wine runner, install a system Wine runner and use it instead of a Lutris-downloaded runner.
4. If Lutris remains blocked, install and verify the base game with plain Wine first, then return to Lutris later for prefix management.
   For the observed UMU failure:

   ```text
   steamrt3 validation failed
   Could not find sniper_platform_* in ~/.local/share/umu/steamrt3
   Downloading GE-Proton...
   Downloading steamrt3...
   Aborting Proton install due to network error
   ```

   bypass UMU/Proton for the base install. Evil Islands should be tested with system Wine first; Proton/UMU is not required for the first launch check.

Plain Wine fallback:

```text
export WINEPREFIX=\"$HOME/Games/evil-islands-prefix\"
wineboot -u
wine /path/to/gog_evil_islands_ru_installer.exe
```

After installation:

```text
export WINEPREFIX=\"$HOME/Games/evil-islands-prefix\"
wine \"C:/path/to/Evil Islands/Starter.exe\"
```

## Troubleshooting: Lutris cannot find the game executable

If installation finishes but Lutris says it cannot find the executable, the game is probably installed but the Lutris launch path points to a wrong/default `.exe`.

Check inside the Wine prefix:

```text
<prefix>/drive_c/GOG Games/
<prefix>/drive_c/Program Files/
<prefix>/drive_c/Program Files (x86)/
```

For Evil Islands, first try setting Lutris' executable to one of these inside the installed game directory:

```text
Starter.exe
game.exe
```

In Lutris:

1. Right click the game.
2. Open `Configure`.
3. Open `Game options`.
4. Set `Executable` to the real installed `.exe`.
5. Set `Wine prefix` to the prefix that contains the installed game.
6. Save and launch.

If no game `.exe` exists anywhere in the prefix, the GOG installer did not actually install the game. In that case:

1. Verify the downloaded offline installer is the full Russian installer, roughly `640 MB`, not only a small web/Galaxy stub.
2. Re-run that installer inside the existing Wine prefix.
3. If it still does not write game files, create a fresh Wine prefix and run the offline installer there. On modern Wine builds using WOW64 mode, do not force `WINEARCH=win32`; create the prefix without `WINEARCH`.


## Troubleshooting: Wine Mono `iconv.dll` failure

If Wine prints:

```text
Library iconv.dll ... libmono-2.0-x86_64.dll not found
mscoree:load_mono Could not load Mono into this process
```

do not spend time debugging Mono for the first base-game check. Use `innoextract` to unpack the GOG offline installer without running it:

```text
sudo dnf install innoextract
mkdir -p \"$HOME/Games/evil-islands-extracted\"
innoextract -d \"$HOME/Games/evil-islands-extracted\" /path/to/gog_evil_islands_ru_installer.exe
```

Then look for the extracted game files under:

```text
$HOME/Games/evil-islands-extracted/app/
```

Create a Wine prefix and launch the extracted executable from there:

```text
export WINEPREFIX=\"$HOME/Games/evil-islands-prefix\"
wineboot -u
wine \"$HOME/Games/evil-islands-extracted/app/Starter.exe\"
```

If there is no `Starter.exe`, try `game.exe` from the same extracted `app` directory.

If `innoextract` says:

```text
Not a supported Inno Setup installer!
```

and the file is named like `GOG_Galaxy_Evil_Islands.exe`, that is the GOG Galaxy launcher/install helper, not the offline backup installer. Download the offline backup installer from GOG instead. It should be the Russian Windows installer, roughly `640 MB`, with a name closer to `setup_*evil*islands*.exe`, not `GOG_Galaxy_*.exe`.

## Troubleshooting: GLX / `wrong ELF class` under UMU

If launch exits with:

```text
libGL error: MESA-LOADER: failed to open radeonsi ... wrong ELF class: ELFCLASS64
libGL error: failed to load driver: radeonsi
X Error of failed request: GLXBadContext
```

the game is likely being launched through UMU/pressure-vessel with a 32-bit Wine process trying to load incompatible 64-bit OpenGL/Mesa libraries. Do not debug the game yet; fix the runner/runtime first.

Recommended fixes:

1. Install 32-bit Mesa/OpenGL packages on Fedora:
   ```text
   sudo dnf install mesa-dri-drivers.i686 mesa-libGL.i686 libglvnd-glx.i686
   ```
2. In Lutris, avoid UMU/Proton for the base game test:
   - open `Configure`;
   - open `Runner options`;
   - set Wine version to system Wine or a normal Wine runner, not GE-Proton/UMU;
   - disable UMU if the option is present.
3. Re-launch the same installed `Starter.exe`/`game.exe`.

`gamemodeauto: dlopen failed - libgamemode.so` is not the relevant failure; it is optional.

## Troubleshooting: game renders in a corner but mouse maps to full screen

If the game image occupies only part of the monitor while mouse coordinates behave as if the game filled the whole screen, fix Wine/display scaling before testing gameplay.

Recommended order:

1. Run the game's separate options/configuration program from the install directory and set the game resolution to the actual desktop resolution, or to a conservative 4:3 resolution such as `1024x768` for testing. GOG forum reports this exact corner-rendering symptom when the game resolution is misconfigured.
2. In `winecfg` for the same prefix, open `Graphics` and enable `Emulate a virtual desktop`. Set the virtual desktop to the same resolution selected in the game options, e.g. `1024x768`.
3. In `winecfg`, keep DPI at `96` for testing.
4. If running under Wayland with display scaling/fractional scaling, retry from an X11/Xorg session or disable desktop scaling temporarily.
5. If Lutris has Gamescope enabled, disable it for this test; if it is disabled and the issue persists, try Gamescope later as an explicit scaling wrapper.

If changing the game's own resolution does not fix mouse mapping:

1. Force Wine virtual desktop first; this is more important than the in-game resolution:
   ```text
   export WINEPREFIX=\"/path/to/prefix\"
   winecfg
   ```
   In `Graphics`: enable `Emulate a virtual desktop`, set `1024x768`, DPI `96`.
2. Launch the game while the virtual desktop is enabled. The game should appear inside a Wine desktop window; test whether mouse coordinates now match the rendered image.
3. If it still maps incorrectly under GNOME Wayland, log out and choose `GNOME on Xorg`, or disable display scaling/fractional scaling and retry.
4. If Xorg fixes it, keep Xorg for this project. If not, test Gamescope as an explicit scaler:
   ```text
   gamescope -w 1024 -h 768 -W 1024 -H 768 -- wine /path/to/Starter.exe
   ```

## Polish characters under Wine

If Polish text loads but diacritics are missing or shown as `?`, run the game with a Polish locale so Wine selects the correct ANSI codepage for legacy text.

Fedora setup:

```text
sudo dnf install glibc-langpack-pl
locale -a
```

Verify that `pl_PL.utf8` or `pl_PL.UTF-8` is listed.

For a terminal launch:

```text
export WINEPREFIX=\"/path/to/prefix\"
LANG=pl_PL.UTF-8 LC_ALL=pl_PL.UTF-8 wine /path/to/Starter.exe
```

For Lutris:

1. Open `Configure`.
2. Open `System options`.
3. Add environment variables:
   ```text
   LANG=pl_PL.UTF-8
   LC_ALL=pl_PL.UTF-8
   ```
4. Save and relaunch.

If diacritics are still broken, install common Windows fonts into the same prefix:

```text
export WINEPREFIX=\"/path/to/prefix\"
winetricks corefonts
```

## Fullscreen scaling while preserving correct mouse mapping

Once `Emulate a virtual desktop` fixes mouse mapping, fullscreen should be treated as a scaling wrapper problem, not as an Evil Islands setting.

Options:

1. Keep the Wine virtual desktop at the game resolution, e.g. `1024x768`, for debugging and automation.
2. Increase the Wine virtual desktop to a larger 4:3 resolution, e.g. `1280x960` or `1600x1200`, and set the game to the same resolution if available.
3. Use Gamescope to scale a stable internal resolution to fullscreen:
   ```text
   gamescope -f -w 1024 -h 768 -W 1920 -H 1080 -- wine /path/to/Starter.exe
   ```

For the companion project, stable mouse mapping is more important than true fullscreen.
