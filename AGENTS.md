# Scrcpy App Dock — Agent Guide

Tauri 2 desktop app. Launch Android apps from USB/WiFi-connected devices into independent scrcpy windows.

## Stack

| Layer | Tech |
|-------|------|
| Shell | Tauri 2 (Rust backend + WebView frontend) |
| Frontend | React 18 + TypeScript + Vite |
| Backend | Rust (`src-tauri/`) |
| Android bridge | Java ContentProvider APK (`helper-apk/`) |
| Device control | adb + scrcpy |

## Project Layout

```
scrcpy-app-dock/
├── src-tauri/            # Rust backend
│   ├── src/
│   │   ├── adb/mod.rs    # adb wrapper + bridge enrichment
│   │   ├── commands/     # Tauri command handlers
│   │   ├── config/       # Config persistence (app-dock.json)
│   │   ├── models.rs     # Shared types
│   │   └── tests.rs      # Rust tests
│   ├── Cargo.toml
│   └── helper.apk        # Embedded bridge APK (binary)
├── app/                  # React frontend
│   └── src/
│       ├── App.tsx       # Main component
│       ├── api.ts        # Tauri invoke wrappers
│       └── types.ts      # TypeScript types
├── helper-apk/           # Bridge APK source (Java + build script)
│   ├── build.ps1         # PowerShell build script
│   └── src/main/
│       ├── AndroidManifest.xml
│       └── java/.../BridgeProvider.java
└── package.json          # npm scripts
```

## Commands

| Command | Dir | Purpose |
|---------|-----|---------|
| `npm run tauri:dev` | root | Dev mode (Vite + Tauri) |
| `npm run tauri:build` | root | Production build |
| `cargo check` | src-tauri | Fast Rust compile check |
| `cargo test` | src-tauri | Run Rust tests |
| `cargo build` | src-tauri | Full Rust build |
| `powershell -File build.ps1` | helper-apk | Rebuild bridge APK |

After rebuilding `helper.apk`, copy it to `src-tauri/helper.apk` and bump `expected_version` in `src/adb/mod.rs`.

## Architecture: App Icon Fetching

Single source: on-device ContentProvider bridge (`com.scrcpyappdock.bridge`).

Flow:
1. `scan_apps` → `adb scan_apps()` → returns package/activity list
2. Restore cached labels + icon paths from `app-dock.json` (checks file exists)
3. Frontend calls `refreshAppMetadata` for apps without icons → `bridge_fetch_label_and_icon`
4. Bridge returns label + Base64-encoded PNG via `content query`
5. Icon written to `{app_config_dir}/app-metadata/{pkg}.png`
6. Frontend loads via `convertFileSrc` + `assetProtocol` scope (`$APPDATA/**`)

No HTTP scraping. No aapt APK extraction. No online-metadata.json.

## Bridge APK

- Package: `com.scrcpyappdock.bridge`
- ContentProvider authority: `com.scrcpyappdock.bridge`
- URI: `content://com.scrcpyappdock.bridge/{package_name}`
- Projections: `label`, `icon_png` (Base64 NO_WRAP)
- Permissions: `QUERY_ALL_PACKAGES`
- `targetSdkVersion: 35`, `minSdkVersion: 24`
- Version tracking: `android:versionName` in manifest, checked by Rust at startup

## Key Design Decisions

- Icons are flat files: `app-metadata/{pkg}.png` — file existence IS the cache indicator
- Bridge install checked once per session; `BRIDGE_INSTALL_FAILED` static flag prevents retry spam
- Frontend enrichment runs fire-and-forget in batches of 5
- Config restore verifies icon file exists before using cached path
- `parse_cursor_column` handles comma-separated multi-column output from `content query`
