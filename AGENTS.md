# AGENTS.md

This file is for future coding agents working on this repository.

## Project Summary

This project is a Windows-first desktop manager for launching real Android phone apps in independent desktop windows by orchestrating external `adb` and `scrcpy` binaries.

The app is not an emulator, not a Phone Link plugin, and not a scrcpy fork. It must not modify scrcpy source code, root the phone, modify Android system files, or install a companion APK on the phone.

Current target device used during development: Meizu 21 Pro.

## User Requirements And Boundaries

- Current implementation target is Windows only.
- It is acceptable to leave architecture seams for future macOS/Linux support, but do not implement or test non-Windows behavior now unless explicitly requested.
- Do not install anything without first explaining what it is for and asking for permission.
- Do not install anything on the Android phone.
- Do not generate installer packages by default. Use the no-bundle executable build.
- `scrcpy` must remain an external runtime dependency. Replacing scrcpy should not require changing project code.
- ADB and scrcpy command construction must stay centralized in adapter layers, not scattered through UI code.
- Notification/SMS reading is best-effort through ADB only. If Android does not expose notification text through `dumpsys notification`, do not force it with a phone-side app unless the user changes this requirement.

## Installed Local Tooling Known In This Workspace

The user approved installing a normal Android SDK command-line setup for `aapt`.

- JDK 21:
  - `C:\Program Files\Eclipse Adoptium\jdk-21.0.11.10-hotspot`
- Android SDK:
  - `C:\Users\obuw\AppData\Local\Android\Sdk`
- Android Build Tools 35.0.0:
  - `C:\Users\obuw\AppData\Local\Android\Sdk\build-tools\35.0.0`
- `aapt.exe`:
  - `C:\Users\obuw\AppData\Local\Android\Sdk\build-tools\35.0.0\aapt.exe`
- `aapt2.exe`:
  - `C:\Users\obuw\AppData\Local\Android\Sdk\build-tools\35.0.0\aapt2.exe`
- Existing scrcpy runtime:
  - `D:\tool\scrcpy-win64-v4.0`
- Existing adb:
  - `D:\tool\scrcpy-win64-v4.0\adb.exe`
- Existing scrcpy:
  - `D:\tool\scrcpy-win64-v4.0\scrcpy.exe`

Do not assume more Android tooling is allowed. Ask before installing or downloading anything.

## Current Implementation Notes

- Desktop stack: Tauri v2 + React/Vite.
- Main app branch used by Codex: `codex/windows-mvp`.
- Runtime/config/log data is stored under Tauri app config directory.
- Actual Windows config/cache directory seen during development:
  - `C:\Users\obuw\AppData\Roaming\local.scrcpy-app-dock`
- Main config file:
  - `C:\Users\obuw\AppData\Roaming\local.scrcpy-app-dock\app-dock.json`
- App metadata/icon cache:
  - `C:\Users\obuw\AppData\Roaming\local.scrcpy-app-dock\app-metadata`
- Logs:
  - `C:\Users\obuw\AppData\Roaming\local.scrcpy-app-dock\logs`

## Key Features Already Implemented

- Device discovery through ADB, including multi-device support.
- Apps are grouped by device.
- Launcher app scanning via Android package manager commands.
- App names are enriched from APK metadata with `aapt dump badging`.
- App icons are cached from APK metadata.
- Adaptive/vector icons are rendered to cached SVG when possible.
- Favorite apps are shown first.
- App ordering can be changed by drag and drop and is persisted per device.
- App launching is handled through scrcpy virtual display mode.
- Running scrcpy windows are tracked by this app.
- Basic layout save/restore exists.
- Notification/SMS panel reads current Android notifications through ADB best-effort polling.
- Black console windows for spawned runtime checks/processes are hidden on Windows where the code controls process creation.

## Important App Icon Details

Icon handling lives in `src-tauri/src/adb/mod.rs`.

The current flow:

1. `adb shell pm path <package>` finds the installed APK.
2. `adb pull <remote base.apk>` caches it locally.
3. `aapt dump badging <base.apk>` reads app label and launcher icon metadata.
4. If the icon path is `png`, `webp`, `jpg`, or `jpeg`, extract it from the APK with Windows `tar.exe`.
5. If the icon path is XML/adaptive/vector, use `aapt dump xmltree` and `aapt2 dump resources` to resolve resources, then render supported VectorDrawable/adaptive icon data to `icon.svg`.
6. If XML rendering fails, fall back to a renderable image resource from the APK.

Known tested example:

- Package: `com.max.xiaoheihe`
- App: 小黑盒
- Its true launcher icon is adaptive/vector, not the colorful PNG asset.
- Foreground color observed: `#393c3f`
- Background color observed: `#f1f2f3`

## Build And Verification Commands

Run from repository root: `D:\codex\scrcpy-app-dock`.

Frontend build:

```powershell
$env:Path = 'C:\Program Files\nodejs;' + $env:Path
& 'C:\Program Files\nodejs\npm.cmd' run build
```

Rust tests:

```powershell
& cmd.exe /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=x64 && set PATH=%USERPROFILE%\.cargo\bin;%PATH% && "%USERPROFILE%\.cargo\bin\cargo.exe" test --manifest-path src-tauri\Cargo.toml'
```

Build Windows executable only, without installer bundles:

```powershell
& cmd.exe /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=x64 && set PATH=C:\Program Files\nodejs;%USERPROFILE%\.cargo\bin;%PATH% && "C:\Program Files\nodejs\npm.cmd" run tauri:build:exe'
```

Executable output:

```text
D:\codex\scrcpy-app-dock\src-tauri\target\release\scrcpy-app-dock.exe
```

## Git Notes

- Repository is initialized.
- Current branch used during development: `codex/windows-mvp`.
- Recent important commits:
  - `18aa18e Redesign launcher and add app metadata`
  - `3d4d448 Render adaptive app icons`
- Before editing, run `git status --short --branch`.
- Do not revert user changes.
- Avoid committing build artifacts, temporary APK extracts, or cache directories.

## UX Direction

The user does not want a technical control panel as the home screen.

Home should feel like an app launcher:

- Device selector/status should be visible but not dominate.
- Apps should be shown as recognizable app cards/grid, not a long technical table.
- Search should say app-oriented wording, not "Activity".
- ADB/scrcpy/aapt paths belong in Settings.
- Package names and activities can exist as secondary/debug details, not primary UI.
- SMS/notification UI should show readable sender/source and message body, not raw `String(...)`, package internals, or serial numbers.

## Cautions For Future Work

- First scan with icon enrichment may be slow because APKs are pulled and cached.
- ADB notification parsing is inherently fragile across Android versions and OEM skins.
- Some app icons may use Android vector features not yet supported by the simple SVG renderer. If an icon is wrong, inspect that package's `aapt dump badging`, `aapt dump xmltree`, and `aapt2 dump resources` output before changing heuristics.
- Do not use Android Studio/emulator/Gradle phone projects unless the user explicitly approves. The current project does not need a phone-side APK.
- If adding any dependency or SDK tool, explain why and ask first.
