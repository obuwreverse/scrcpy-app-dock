# Scrcpy App Dock — Agent Guide

Tauri 2 desktop app. Launch Android apps from USB/WiFi-connected devices into independent scrcpy windows.

## Stack

| Layer | Tech |
|-------|------|
| Shell | Tauri 2 (Rust backend + WebView frontend) |
| Frontend | React 18 + TypeScript + Vite |
| Backend | Rust (`src-tauri/`) |
| Android bridge | Java ContentProvider APK (`helper-apk/`) |
| Device control | adb + scrcpy 4.0 |

## Project Layout

```
scrcpy-app-dock/
├── src-tauri/               # Rust backend
│   ├── src/
│   │   ├── main.rs           # Entry point
│   │   ├── lib.rs            # Tauri command registration
│   │   ├── adb/mod.rs        # adb wrapper + bridge enrichment (~880 lines)
│   │   ├── commands/mod.rs   # All Tauri command handlers
│   │   ├── config/mod.rs     # Config persistence (app-dock.json)
│   │   ├── models.rs         # Shared types (AppEntry, LaunchProfile, etc.)
│   │   ├── scrcpy/mod.rs     # scrcpy argument builder
│   │   ├── process/mod.rs    # Window process manager
│   │   ├── logging/mod.rs    # Log file read/write
│   │   ├── state.rs          # AppState
│   │   └── tests.rs          # Rust tests
│   ├── Cargo.toml
│   └── helper.apk            # Embedded bridge APK (binary, from helper-apk/)
├── app/                      # React frontend
│   └── src/
│       ├── App.tsx           # Main component (~1300 lines)
│       ├── api.ts            # Tauri invoke wrappers
│       ├── types.ts          # TypeScript types
│       └── styles.css        # Styles (minimized)
├── helper-apk/               # Bridge APK source
│   ├── build.ps1             # PowerShell build script
│   └── src/main/
│       ├── AndroidManifest.xml
│       └── java/com/scrcpyappdock/bridge/BridgeProvider.java
└── package.json              # npm scripts
```

## Commands

| Command | Dir | Purpose |
|---------|-----|---------|
| `npm run tauri:dev` | root | Dev mode (Vite dev server + Tauri window) |
| `npm run tauri:build` | root | Production build (bundled exe) |
| `cargo check` | `src-tauri/` | Fast Rust compile check |
| `cargo test` | `src-tauri/` | Run Rust tests |
| `cargo build` | `src-tauri/` | Full Rust debug build |
| `powershell -File build.ps1` | `helper-apk/` | Rebuild bridge APK |
| `npx tsc --noEmit` | root | TypeScript type-check |

### Rebuilding the Bridge APK

```powershell
cd helper-apk
powershell -File build.ps1
# Copy to src-tauri/
copy helper.apk ..\src-tauri\helper.apk
# Bump expected_version in src/adb/mod.rs if manifest version changed
```

The Rust code auto-detects outdated bridge versions via `dumpsys package` and reinstalls.

## Architecture

### App Icon Fetching

Single source: on-device ContentProvider bridge (`com.scrcpyappdock.bridge`).

Flow:
1. `scan_apps` → `adb query-activities` → returns package/activity list
2. Restore cached labels + icon paths from `app-dock.json` (checks file exists on disk)
3. Frontend `enrichAppsInBackground` calls `refreshAppMetadata` for apps without icons
4. Each call → `bridge_fetch_label_and_icon` → `adb shell content query` (label + icon_png)
5. Bridge returns label + Base64-encoded PNG via cursor
6. Icon decoded and written to `{app_config_dir}/app-metadata/{pkg}.png`
7. Frontend loads via `convertFileSrc` + `assetProtocol` scope (`$APPDATA/**`)

Icon cache is flat: `app-metadata/{package_name}.png`. File existence IS the cache indicator. Batch size = 5 concurrent queries.

### Window Launching

Each app launches a scrcpy virtual display process:

```
scrcpy -s <serial> \
  --window-title <app_name> \
  --new-display=<width>x<height>/<dpi> \
  --start-app=+<package_name> \
  --window-x <x> --window-y <y> \
  --window-width <w> --window-height <h>
```

Window positions are saved to `app-dock.json` when closing, and restored on next launch. The `profileForDevice` function merges `lastLaunchProfile` (runtime) with `launchDefaults` (config cache) and `fallback` (global defaults).

### Config (`app-dock.json`)

Stored at `{app_config_dir}/app-dock.json`. Contains: runtime paths, device list, per-app cached labels/icon paths/last window profiles, favorites, layouts, global defaults.

### Logging

- Frontend `addLog` writes to ephemeral React state (cleared on restart)
- Rust `append_log` writes to `{app_config_dir}/logs/app.log` (truncated on startup)
- Frontend polls log file every 2 seconds, merges new lines
- Launch commands are logged with full scrcpy argument string

## Bridge APK Details

- Package: `com.scrcpyappdock.bridge`
- ContentProvider authority: `com.scrcpyappdock.bridge`
- URI: `content://com.scrcpyappdock.bridge/{package_name}`
- Projections: `label`, `icon_png` (Base64 NO_WRAP)
- Permissions: `QUERY_ALL_PACKAGES`
- `targetSdkVersion: 35`, `minSdkVersion: 24`
- Version tracked via `android:versionName` in manifest
- Icon rendered at 192dp × density, PNG compressed, Base64-encoded in cursor
- label and icon in separate try-catch: label always returned even if icon rendering fails

## Key Patterns

- `parse_cursor_column`: handles comma-separated multi-column output from `content query`
- `BRIDGE_INSTALL_FAILED`: static AtomicBool, prevents retry spam after failed install
- `BRIDGE_VERSION_LOGGED`: suppresses repeated "already installed" logs
- Config `iconCachePath` restore verifies file existence before applying stale path
- `run_blocking` wraps sync Rust work for Tauri async commands

## Active Timers

| Interval | Purpose | Cost |
|----------|---------|------|
| 1.5s | Check child process liveness | In-memory, zero I/O |
| 2s | Poll backend log file | ~few KB disk read |
| 60s | Battery status (`dumpsys battery`) | One adb shell |

## Notes

- Meizu/Flyme devices: `media volume` command unavailable; use `input keyevent VOLUME_UP/DOWN` instead
- The `device-card` CSS class test failure is a known pre-existing issue
- `app-dock.json` stores hardcoded default adb/scrcpy paths — update if SDK location changes
