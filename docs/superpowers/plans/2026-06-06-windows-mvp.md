# Windows MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the first Windows MVP that scans multiple Android devices, lists launchable apps grouped by device, launches selected apps in independent scrcpy virtual-display windows, and tracks/closes those processes.

**Architecture:** Use Tauri v2 with a React/TypeScript frontend and Rust backend. The frontend calls Tauri commands through `@tauri-apps/api/core` `invoke`, while Rust owns adb invocation, scrcpy command construction, config persistence, process tracking, and logs. Keep adb and scrcpy command construction in dedicated backend adapters.

**Tech Stack:** Tauri v2, Rust 2021, React, TypeScript, Vite, serde, serde_json, chrono, uuid, directories, parking_lot.

---

## References

- Design spec: `docs/superpowers/specs/2026-06-06-scrcpy-app-dock-design.md`
- Tauri v2 command docs: `https://v2.tauri.app/develop/calling-rust/`
- Tauri v2 project docs: `https://v2.tauri.app/start/create-project/`

## Scope Check

This plan implements the Windows MVP only. It intentionally does not implement app icon extraction or native window focusing. SMS/notification display, when present, must use no-install ADB probing only and must fail clearly when the phone does not expose readable content.

## File Structure

Create these files:

- `package.json` - frontend scripts and Tauri npm dependencies.
- `index.html` - Vite entry.
- `tsconfig.json` - TypeScript project settings.
- `vite.config.ts` - Vite config.
- `app/src/main.tsx` - React entry.
- `app/src/App.tsx` - main workbench UI.
- `app/src/api.ts` - typed Tauri invoke wrappers.
- `app/src/types.ts` - frontend DTOs matching Rust serde models.
- `app/src/styles.css` - compact desktop utility styling.
- `src-tauri/Cargo.toml` - Rust dependencies.
- `src-tauri/build.rs` - Tauri build hook.
- `src-tauri/tauri.conf.json` - Tauri app config.
- `src-tauri/capabilities/default.json` - default Tauri permissions.
- `src-tauri/src/main.rs` - binary entry.
- `src-tauri/src/lib.rs` - Tauri builder and command registration.
- `src-tauri/src/models.rs` - shared backend DTOs.
- `src-tauri/src/error.rs` - app error type.
- `src-tauri/src/state.rs` - managed application state.
- `src-tauri/src/config/mod.rs` - JSON config manager.
- `src-tauri/src/adb/mod.rs` - adb adapter.
- `src-tauri/src/scrcpy/mod.rs` - scrcpy adapter.
- `src-tauri/src/process/mod.rs` - scrcpy process manager.
- `src-tauri/src/logging/mod.rs` - minimal file logger.
- `src-tauri/src/commands/mod.rs` - Tauri commands.
- `src-tauri/src/tests.rs` - backend unit tests.

Modify these files:

- `.gitignore` - add Tauri/frontend local artifacts if missing.

## Task 1: Scaffold Tauri and Frontend Project Files

**Files:**
- Create: `package.json`
- Create: `index.html`
- Create: `tsconfig.json`
- Create: `vite.config.ts`
- Create: `app/src/main.tsx`
- Create: `app/src/App.tsx`
- Create: `app/src/api.ts`
- Create: `app/src/types.ts`
- Create: `app/src/styles.css`
- Create: `src-tauri/Cargo.toml`
- Create: `src-tauri/build.rs`
- Create: `src-tauri/tauri.conf.json`
- Create: `src-tauri/capabilities/default.json`
- Create: `src-tauri/src/main.rs`
- Create: `src-tauri/src/lib.rs`

- [ ] **Step 1: Create frontend package metadata**

Create `package.json`:

```json
{
  "name": "scrcpy-app-dock",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite --host 127.0.0.1",
    "build": "tsc && vite build",
    "tauri": "tauri",
    "tauri:dev": "tauri dev",
    "tauri:build": "tauri build"
  },
  "dependencies": {
    "@tauri-apps/api": "^2.0.0",
    "react": "^18.3.1",
    "react-dom": "^18.3.1"
  },
  "devDependencies": {
    "@tauri-apps/cli": "^2.0.0",
    "@types/react": "^18.3.3",
    "@types/react-dom": "^18.3.0",
    "@vitejs/plugin-react": "^4.3.1",
    "typescript": "^5.5.4",
    "vite": "^5.4.0"
  }
}
```

- [ ] **Step 2: Create Vite and TypeScript configuration**

Create `index.html`:

```html
<!doctype html>
<html lang="zh-CN">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Scrcpy App Dock</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/app/src/main.tsx"></script>
  </body>
</html>
```

Create `tsconfig.json`:

```json
{
  "compilerOptions": {
    "target": "ES2020",
    "useDefineForClassFields": true,
    "lib": ["DOM", "DOM.Iterable", "ES2020"],
    "allowJs": false,
    "skipLibCheck": true,
    "esModuleInterop": true,
    "allowSyntheticDefaultImports": true,
    "strict": true,
    "forceConsistentCasingInFileNames": true,
    "module": "ESNext",
    "moduleResolution": "Node",
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "jsx": "react-jsx"
  },
  "include": ["app/src"],
  "references": []
}
```

Create `vite.config.ts`:

```ts
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "es2020",
    minify: false,
    sourcemap: true,
  },
});
```

- [ ] **Step 3: Create minimal React entry**

Create `app/src/main.tsx`:

```tsx
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
```

Create temporary `app/src/App.tsx`:

```tsx
export default function App() {
  return (
    <main className="app-shell">
      <section className="panel">
        <h1>Scrcpy App Dock</h1>
        <p>正在加载设备和运行时状态...</p>
      </section>
    </main>
  );
}
```

Create temporary `app/src/api.ts`:

```ts
export {};
```

Create temporary `app/src/types.ts`:

```ts
export {};
```

Create temporary `app/src/styles.css`:

```css
:root {
  color: #1f2937;
  background: #f4f6f8;
  font-family:
    Inter, "Segoe UI", system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
}

* {
  box-sizing: border-box;
}

body {
  margin: 0;
}

button,
input,
select {
  font: inherit;
}

.app-shell {
  min-height: 100vh;
  padding: 16px;
}

.panel {
  background: #ffffff;
  border: 1px solid #d8dee8;
  border-radius: 8px;
  padding: 16px;
}
```

- [ ] **Step 4: Create Rust Tauri project files**

Create `src-tauri/Cargo.toml`:

```toml
[package]
name = "scrcpy-app-dock"
version = "0.1.0"
description = "Launch Android apps from real devices in independent scrcpy windows"
authors = ["Codex"]
edition = "2021"

[lib]
name = "scrcpy_app_dock_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = [] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
chrono = { version = "0.4", features = ["serde"] }
directories = "5"
parking_lot = "0.12"
thiserror = "1"
uuid = { version = "1", features = ["v4", "serde"] }
```

Create `src-tauri/build.rs`:

```rust
fn main() {
    tauri_build::build()
}
```

Create `src-tauri/tauri.conf.json`:

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "Scrcpy App Dock",
  "version": "0.1.0",
  "identifier": "local.scrcpy-app-dock",
  "build": {
    "beforeDevCommand": "npm run dev",
    "devUrl": "http://127.0.0.1:1420",
    "beforeBuildCommand": "npm run build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [
      {
        "title": "Scrcpy App Dock",
        "width": 1180,
        "height": 760,
        "minWidth": 980,
        "minHeight": 640
      }
    ],
    "security": {
      "csp": null
    }
  },
  "bundle": {
    "active": true,
    "targets": "all",
    "icon": []
  }
}
```

Create `src-tauri/capabilities/default.json`:

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Default application permissions",
  "windows": ["main"],
  "permissions": ["core:default"]
}
```

Create `src-tauri/src/main.rs`:

```rust
fn main() {
    scrcpy_app_dock_lib::run();
}
```

Create `src-tauri/src/lib.rs`:

```rust
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

- [ ] **Step 5: Verify scaffold formatting/build reaches dependency resolution**

Run:

```powershell
npm install
npm run build
```

Expected:

- `npm install` installs frontend dependencies.
- `npm run build` succeeds or fails only because Tauri/Rust dependencies are not installed yet.

If `npm` is not available in PATH, locate Node/npm and document the local command used.

- [ ] **Step 6: Commit scaffold**

Run:

```powershell
git add package.json index.html tsconfig.json vite.config.ts app src-tauri
git commit -m "chore: scaffold tauri desktop app"
```

## Task 2: Add Shared Backend Models and Error Handling

**Files:**
- Create: `src-tauri/src/models.rs`
- Create: `src-tauri/src/error.rs`
- Modify: `src-tauri/src/lib.rs`
- Create: `src-tauri/src/tests.rs`

- [ ] **Step 1: Write model serialization tests**

Create `src-tauri/src/tests.rs`:

```rust
use crate::models::{AppEntry, DeviceInfo, DeviceState, LaunchProfile};

#[test]
fn app_entry_serializes_with_device_identity() {
    let app = AppEntry {
        device_serial: "SERIAL_A".to_string(),
        label: "WeChat".to_string(),
        alias: None,
        package_name: "com.tencent.mm".to_string(),
        activity_name: ".ui.LauncherUI".to_string(),
        favorite: true,
        icon_cache_path: None,
        launch_defaults: LaunchProfile::default(),
    };

    let json = serde_json::to_string(&app).unwrap();
    assert!(json.contains("SERIAL_A"));
    assert!(json.contains("com.tencent.mm"));
}

#[test]
fn device_info_keeps_unauthorized_state() {
    let device = DeviceInfo {
        serial: "SERIAL_B".to_string(),
        display_name: "SERIAL_B".to_string(),
        model: None,
        manufacturer: None,
        state: DeviceState::Unauthorized,
        is_default: false,
    };

    assert_eq!(serde_json::to_value(device).unwrap()["state"], "unauthorized");
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml app_entry_serializes_with_device_identity device_info_keeps_unauthorized_state
```

Expected: FAIL because `models` module does not exist.

- [ ] **Step 3: Implement shared models**

Create `src-tauri/src/models.rs`:

```rust
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub adb: RuntimeCheck,
    pub scrcpy: RuntimeCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCheck {
    pub path: String,
    pub available: bool,
    pub version: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub display_name: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub state: DeviceState,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceState {
    Connected,
    Offline,
    Unauthorized,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub device_serial: String,
    pub label: String,
    pub alias: Option<String>,
    pub package_name: String,
    pub activity_name: String,
    pub favorite: bool,
    pub icon_cache_path: Option<String>,
    pub launch_defaults: LaunchProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProfile {
    pub virtual_display: VirtualDisplayDefaults,
    pub window: WindowDefaults,
    pub input: InputDefaults,
    pub audio: AudioDefaults,
    pub show_system_decorations: bool,
    pub extra_scrcpy_args: Vec<String>,
}

impl Default for LaunchProfile {
    fn default() -> Self {
        Self {
            virtual_display: VirtualDisplayDefaults::default(),
            window: WindowDefaults::default(),
            input: InputDefaults::default(),
            audio: AudioDefaults::default(),
            show_system_decorations: true,
            extra_scrcpy_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VirtualDisplayDefaults {
    pub width: u32,
    pub height: u32,
    pub dpi: Option<u32>,
}

impl Default for VirtualDisplayDefaults {
    fn default() -> Self {
        Self {
            width: 1080,
            height: 2400,
            dpi: Some(420),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowDefaults {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Default for WindowDefaults {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: Some(420),
            height: Some(900),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InputDefaults {
    pub mode: InputMode,
    pub extra_args: Vec<String>,
}

impl Default for InputDefaults {
    fn default() -> Self {
        Self {
            mode: InputMode::Default,
            extra_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InputMode {
    Default,
    Disabled,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDefaults {
    pub enabled: bool,
}

impl Default for AudioDefaults {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub profile: LaunchProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningWindow {
    pub id: String,
    pub device_serial: String,
    pub device_display_name: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub pid: u32,
    pub started_at: DateTime<Utc>,
    pub profile: LaunchProfile,
    pub state: RunningWindowState,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunningWindowState {
    Starting,
    Running,
    Exited,
    Failed,
}
```

- [ ] **Step 4: Implement serializable app error**

Create `src-tauri/src/error.rs`:

```rust
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
```

- [ ] **Step 5: Register modules**

Modify `src-tauri/src/lib.rs`:

```rust
pub mod error;
pub mod models;

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

- [ ] **Step 6: Run tests and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
git add src-tauri/src
git commit -m "feat: add shared backend models"
```

Expected: tests PASS.

## Task 3: Implement Config Manager

**Files:**
- Create: `src-tauri/src/config/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/tests.rs`

- [ ] **Step 1: Add failing config tests**

Append to `src-tauri/src/tests.rs`:

```rust
use crate::config::AppConfig;

#[test]
fn default_config_points_to_external_scrcpy_runtime() {
    let config = AppConfig::default();
    assert_eq!(
        config.runtime.scrcpy_path,
        r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe"
    );
    assert_eq!(config.defaults.virtual_display.width, 1080);
}

#[test]
fn favorite_key_includes_device_serial() {
    let key = crate::config::FavoriteAppKey {
        device_serial: "A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
    };

    assert_eq!(key.stable_key(), "A|pkg|.Main");
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml default_config_points_to_external_scrcpy_runtime favorite_key_includes_device_serial
```

Expected: FAIL because `config` module does not exist.

- [ ] **Step 3: Implement config models and load/save**

Create `src-tauri/src/config/mod.rs`:

```rust
use crate::error::AppResult;
use crate::models::LaunchProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub runtime: RuntimeConfig,
    pub default_device_serial: Option<String>,
    pub devices: BTreeMap<String, DeviceConfig>,
    pub favorites: Vec<FavoriteAppKey>,
    pub layouts: Vec<LayoutConfig>,
    pub defaults: LaunchProfile,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            runtime: RuntimeConfig::default(),
            default_device_serial: None,
            devices: BTreeMap::new(),
            favorites: Vec::new(),
            layouts: Vec::new(),
            defaults: LaunchProfile::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub adb_path: String,
    pub scrcpy_path: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            adb_path: "runtime/adb/adb.exe".to_string(),
            scrcpy_path: r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceConfig {
    pub display_name: String,
    pub apps: BTreeMap<String, CachedAppConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedAppConfig {
    pub label: String,
    pub alias: Option<String>,
    pub package_name: String,
    pub activity_name: String,
    pub favorite: bool,
    pub icon_cache_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteAppKey {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
}

impl FavoriteAppKey {
    pub fn stable_key(&self) -> String {
        format!("{}|{}|{}", self.device_serial, self.package_name, self.activity_name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutConfig {
    pub id: String,
    pub name: String,
    pub items: Vec<LayoutItemConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutItemConfig {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub profile: LaunchProfile,
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> AppResult<AppConfig> {
        if !self.path.exists() {
            let config = AppConfig::default();
            self.save(&config)?;
            return Ok(config);
        }

        let data = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn save(&self, config: &AppConfig) -> AppResult<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        let data = serde_json::to_string_pretty(config)?;
        fs::write(&self.path, data)?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
```

- [ ] **Step 4: Register config module**

Modify `src-tauri/src/lib.rs`:

```rust
pub mod config;
pub mod error;
pub mod models;

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

- [ ] **Step 5: Run tests and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml default_config_points_to_external_scrcpy_runtime favorite_key_includes_device_serial
git add src-tauri/src
git commit -m "feat: add json config manager"
```

Expected: tests PASS.

## Task 4: Implement ADB Adapter

**Files:**
- Create: `src-tauri/src/adb/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/tests.rs`

- [ ] **Step 1: Add failing adb parser tests**

Append to `src-tauri/src/tests.rs`:

```rust
use crate::adb::{parse_adb_devices, parse_launcher_activities};
use crate::models::DeviceState;

#[test]
fn parses_multiple_adb_devices() {
    let output = "List of devices attached\r\nSERIAL_A\tdevice\r\nSERIAL_B\tunauthorized\r\nSERIAL_C\toffline\r\n";
    let devices = parse_adb_devices(output, None);

    assert_eq!(devices.len(), 3);
    assert_eq!(devices[0].serial, "SERIAL_A");
    assert_eq!(devices[0].state, DeviceState::Connected);
    assert_eq!(devices[1].state, DeviceState::Unauthorized);
    assert_eq!(devices[2].state, DeviceState::Offline);
}

#[test]
fn parses_brief_launcher_activity_output() {
    let output = "com.tencent.mm/.ui.LauncherUI\ncom.example/.MainActivity\n";
    let apps = parse_launcher_activities("SERIAL_A", output);

    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].device_serial, "SERIAL_A");
    assert_eq!(apps[0].package_name, "com.tencent.mm");
    assert_eq!(apps[0].activity_name, ".ui.LauncherUI");
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml parses_multiple_adb_devices parses_brief_launcher_activity_output
```

Expected: FAIL because `adb` module does not exist.

- [ ] **Step 3: Implement adb adapter**

Create `src-tauri/src/adb/mod.rs`:

```rust
use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceInfo, DeviceState, LaunchProfile};
use std::process::Command;

pub struct AdbAdapter {
    adb_path: String,
}

impl AdbAdapter {
    pub fn new(adb_path: String) -> Self {
        Self { adb_path }
    }

    pub fn check(&self) -> AppResult<String> {
        let output = Command::new(&self.adb_path).arg("version").output()?;
        if !output.status.success() {
            return Err(AppError::Message(String::from_utf8_lossy(&output.stderr).to_string()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn list_devices(&self, default_serial: Option<&str>) -> AppResult<Vec<DeviceInfo>> {
        let output = Command::new(&self.adb_path).arg("devices").output()?;
        if !output.status.success() {
            return Err(AppError::Message(String::from_utf8_lossy(&output.stderr).to_string()));
        }
        Ok(parse_adb_devices(
            &String::from_utf8_lossy(&output.stdout),
            default_serial,
        ))
    }

    pub fn scan_apps(&self, serial: &str) -> AppResult<Vec<AppEntry>> {
        let output = Command::new(&self.adb_path)
            .args([
                "-s",
                serial,
                "shell",
                "cmd",
                "package",
                "query-activities",
                "--brief",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
            ])
            .output()?;

        if !output.status.success() {
            return Err(AppError::Message(String::from_utf8_lossy(&output.stderr).to_string()));
        }

        Ok(parse_launcher_activities(
            serial,
            &String::from_utf8_lossy(&output.stdout),
        ))
    }
}

pub fn parse_adb_devices(output: &str, default_serial: Option<&str>) -> Vec<DeviceInfo> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("List of devices") {
                return None;
            }

            let mut parts = trimmed.split_whitespace();
            let serial = parts.next()?.to_string();
            let raw_state = parts.next().unwrap_or("offline");
            let state = match raw_state {
                "device" => DeviceState::Connected,
                "unauthorized" => DeviceState::Unauthorized,
                _ => DeviceState::Offline,
            };

            Some(DeviceInfo {
                display_name: serial.clone(),
                is_default: default_serial == Some(serial.as_str()),
                serial,
                model: None,
                manufacturer: None,
                state,
            })
        })
        .collect()
}

pub fn parse_launcher_activities(device_serial: &str, output: &str) -> Vec<AppEntry> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains('/') {
                return None;
            }

            let component = trimmed.split_whitespace().last().unwrap_or(trimmed);
            let (package_name, activity_name) = component.split_once('/')?;
            let label = package_name
                .rsplit('.')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or(package_name)
                .to_string();

            Some(AppEntry {
                device_serial: device_serial.to_string(),
                label,
                alias: None,
                package_name: package_name.to_string(),
                activity_name: activity_name.to_string(),
                favorite: false,
                icon_cache_path: None,
                launch_defaults: LaunchProfile::default(),
            })
        })
        .collect()
}
```

- [ ] **Step 4: Register adb module**

Add to `src-tauri/src/lib.rs`:

```rust
pub mod adb;
```

- [ ] **Step 5: Run tests and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml parses_multiple_adb_devices parses_brief_launcher_activity_output
git add src-tauri/src
git commit -m "feat: add adb adapter"
```

Expected: tests PASS.

## Task 5: Implement Scrcpy Adapter

**Files:**
- Create: `src-tauri/src/scrcpy/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/tests.rs`

- [ ] **Step 1: Add failing scrcpy command tests**

Append to `src-tauri/src/tests.rs`:

```rust
use crate::models::{LaunchProfile, LaunchRequest};
use crate::scrcpy::ScrcpyAdapter;

#[test]
fn scrcpy_args_include_device_and_title() {
    let adapter = ScrcpyAdapter::new(r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe".to_string());
    let request = LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "com.tencent.mm".to_string(),
        activity_name: ".ui.LauncherUI".to_string(),
        title: "WeChat".to_string(),
        profile: LaunchProfile::default(),
    };

    let args = adapter.build_args(&request);
    assert!(args.windows(2).any(|pair| pair == ["-s", "SERIAL_A"]));
    assert!(args.windows(2).any(|pair| pair == ["--window-title", "WeChat"]));
}

#[test]
fn scrcpy_args_disable_audio_when_requested() {
    let adapter = ScrcpyAdapter::new("scrcpy".to_string());
    let mut request = LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
        title: "App".to_string(),
        profile: LaunchProfile::default(),
    };
    request.profile.audio.enabled = false;

    let args = adapter.build_args(&request);
    assert!(args.iter().any(|arg| arg == "--no-audio"));
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml scrcpy_args_include_device_and_title scrcpy_args_disable_audio_when_requested
```

Expected: FAIL because `scrcpy` module does not exist.

- [ ] **Step 3: Implement scrcpy adapter**

Create `src-tauri/src/scrcpy/mod.rs`:

```rust
use crate::error::{AppError, AppResult};
use crate::models::LaunchRequest;
use std::process::Command;

pub struct ScrcpyAdapter {
    scrcpy_path: String,
}

impl ScrcpyAdapter {
    pub fn new(scrcpy_path: String) -> Self {
        Self { scrcpy_path }
    }

    pub fn path(&self) -> &str {
        &self.scrcpy_path
    }

    pub fn check_version(&self) -> AppResult<String> {
        let output = Command::new(&self.scrcpy_path).arg("--version").output()?;
        if !output.status.success() {
            return Err(AppError::Message(String::from_utf8_lossy(&output.stderr).to_string()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn build_args(&self, request: &LaunchRequest) -> Vec<String> {
        let mut args = vec![
            "-s".to_string(),
            request.device_serial.clone(),
            "--window-title".to_string(),
            request.title.clone(),
        ];

        args.push("--new-display".to_string());
        args.push(format!(
            "{}x{}",
            request.profile.virtual_display.width, request.profile.virtual_display.height
        ));

        if let Some(dpi) = request.profile.virtual_display.dpi {
            args.push("--display-dpi".to_string());
            args.push(dpi.to_string());
        }

        if let Some(x) = request.profile.window.x {
            args.push("--window-x".to_string());
            args.push(x.to_string());
        }

        if let Some(y) = request.profile.window.y {
            args.push("--window-y".to_string());
            args.push(y.to_string());
        }

        if let Some(width) = request.profile.window.width {
            args.push("--window-width".to_string());
            args.push(width.to_string());
        }

        if let Some(height) = request.profile.window.height {
            args.push("--window-height".to_string());
            args.push(height.to_string());
        }

        if !request.profile.audio.enabled {
            args.push("--no-audio".to_string());
        }

        if !request.profile.show_system_decorations {
            args.push("--no-vd-system-decorations".to_string());
        }

        args.extend(request.profile.input.extra_args.clone());
        args.extend(request.profile.extra_scrcpy_args.clone());
        args
    }
}
```

Important implementation note: before final manual validation, run `D:\tool\scrcpy-win64-v4.0\scrcpy.exe --help` and confirm whether `--new-display`, `--display-dpi`, and `--no-vd-system-decorations` are the exact v4.0 flags. If v4.0 differs, change only this file and the tests.

- [ ] **Step 4: Register scrcpy module**

Add to `src-tauri/src/lib.rs`:

```rust
pub mod scrcpy;
```

- [ ] **Step 5: Run tests and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml scrcpy_args_include_device_and_title scrcpy_args_disable_audio_when_requested
git add src-tauri/src
git commit -m "feat: add scrcpy adapter"
```

Expected: tests PASS.

## Task 6: Implement Process Manager

**Files:**
- Create: `src-tauri/src/process/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/tests.rs`

- [ ] **Step 1: Add failing process key tests**

Append to `src-tauri/src/tests.rs`:

```rust
use crate::process::RunningWindowKey;

#[test]
fn running_window_key_separates_devices() {
    let a = RunningWindowKey::new("A", "com.tencent.mm", ".Main");
    let b = RunningWindowKey::new("B", "com.tencent.mm", ".Main");

    assert_ne!(a, b);
    assert_eq!(a.as_string(), "A|com.tencent.mm|.Main");
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml running_window_key_separates_devices
```

Expected: FAIL because `process` module does not exist.

- [ ] **Step 3: Implement process manager**

Create `src-tauri/src/process/mod.rs`:

```rust
use crate::error::{AppError, AppResult};
use crate::models::{LaunchRequest, RunningWindow, RunningWindowState};
use crate::scrcpy::ScrcpyAdapter;
use chrono::Utc;
use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunningWindowKey {
    device_serial: String,
    package_name: String,
    activity_name: String,
}

impl RunningWindowKey {
    pub fn new(device_serial: &str, package_name: &str, activity_name: &str) -> Self {
        Self {
            device_serial: device_serial.to_string(),
            package_name: package_name.to_string(),
            activity_name: activity_name.to_string(),
        }
    }

    pub fn as_string(&self) -> String {
        format!("{}|{}|{}", self.device_serial, self.package_name, self.activity_name)
    }
}

struct ManagedChild {
    child: Child,
    window: RunningWindow,
}

#[derive(Default)]
pub struct ProcessManager {
    children: BTreeMap<RunningWindowKey, ManagedChild>,
}

impl ProcessManager {
    pub fn list(&mut self) -> Vec<RunningWindow> {
        self.refresh_exited();
        self.children.values().map(|entry| entry.window.clone()).collect()
    }

    pub fn launch(
        &mut self,
        adapter: &ScrcpyAdapter,
        request: LaunchRequest,
        device_display_name: String,
    ) -> AppResult<RunningWindow> {
        self.refresh_exited();
        let key = RunningWindowKey::new(
            &request.device_serial,
            &request.package_name,
            &request.activity_name,
        );

        if let Some(existing) = self.children.get(&key) {
            return Ok(existing.window.clone());
        }

        let args = adapter.build_args(&request);
        let child = Command::new(adapter.path())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        let window = RunningWindow {
            id: Uuid::new_v4().to_string(),
            device_serial: request.device_serial.clone(),
            device_display_name,
            package_name: request.package_name.clone(),
            activity_name: request.activity_name.clone(),
            title: request.title.clone(),
            pid: child.id(),
            started_at: Utc::now(),
            profile: request.profile,
            state: RunningWindowState::Running,
        };

        self.children.insert(
            key,
            ManagedChild {
                child,
                window: window.clone(),
            },
        );

        Ok(window)
    }

    pub fn close(&mut self, id: &str) -> AppResult<()> {
        let key = self
            .children
            .iter()
            .find_map(|(key, entry)| (entry.window.id == id).then(|| key.clone()))
            .ok_or_else(|| AppError::Message(format!("running window not found: {id}")))?;

        if let Some(mut entry) = self.children.remove(&key) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }

        Ok(())
    }

    pub fn close_all(&mut self) {
        for (_, mut entry) in std::mem::take(&mut self.children) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    }

    fn refresh_exited(&mut self) {
        self.children.retain(|_, entry| match entry.child.try_wait() {
            Ok(Some(_)) => false,
            Ok(None) => true,
            Err(_) => false,
        });
    }
}
```

- [ ] **Step 4: Register process module**

Add to `src-tauri/src/lib.rs`:

```rust
pub mod process;
```

- [ ] **Step 5: Run tests and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml running_window_key_separates_devices
git add src-tauri/src
git commit -m "feat: track scrcpy processes"
```

Expected: tests PASS.

## Task 7: Wire Tauri State and Commands

**Files:**
- Create: `src-tauri/src/state.rs`
- Create: `src-tauri/src/commands/mod.rs`
- Create: `src-tauri/src/logging/mod.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Implement app state**

Create `src-tauri/src/state.rs`:

```rust
use crate::config::{AppConfig, ConfigStore};
use crate::process::ProcessManager;
use parking_lot::Mutex;
use std::path::PathBuf;

pub struct AppState {
    pub config_store: ConfigStore,
    pub config: Mutex<AppConfig>,
    pub process_manager: Mutex<ProcessManager>,
}

impl AppState {
    pub fn new(project_dir: PathBuf) -> Self {
        let config_store = ConfigStore::new(project_dir.join("config").join("app-dock.json"));
        let config = config_store.load().unwrap_or_default();

        Self {
            config_store,
            config: Mutex::new(config),
            process_manager: Mutex::new(ProcessManager::default()),
        }
    }
}
```

- [ ] **Step 2: Implement minimal logger**

Create `src-tauri/src/logging/mod.rs`:

```rust
use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub fn append_log(project_dir: &Path, message: &str) {
    let log_dir = project_dir.join("logs");
    if fs::create_dir_all(&log_dir).is_err() {
        return;
    }

    let path = log_dir.join("app.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {}", Utc::now().to_rfc3339(), message);
    }
}
```

- [ ] **Step 3: Implement commands**

Create `src-tauri/src/commands/mod.rs`:

```rust
use crate::adb::AdbAdapter;
use crate::error::AppResult;
use crate::models::{AppEntry, DeviceInfo, LaunchRequest, RuntimeCheck, RuntimeStatus, RunningWindow};
use crate::scrcpy::ScrcpyAdapter;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> crate::config::AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
pub fn update_config(config: crate::config::AppConfig, state: State<'_, AppState>) -> AppResult<crate::config::AppConfig> {
    state.config_store.save(&config)?;
    *state.config.lock() = config.clone();
    Ok(config)
}

#[tauri::command]
pub fn get_runtime_status(state: State<'_, AppState>) -> RuntimeStatus {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path.clone());
    let scrcpy = ScrcpyAdapter::new(config.runtime.scrcpy_path.clone());

    RuntimeStatus {
        adb: match adb.check() {
            Ok(version) => RuntimeCheck {
                path: config.runtime.adb_path,
                available: true,
                version: Some(version),
                message: None,
            },
            Err(error) => RuntimeCheck {
                path: config.runtime.adb_path,
                available: false,
                version: None,
                message: Some(error.to_string()),
            },
        },
        scrcpy: match scrcpy.check_version() {
            Ok(version) => RuntimeCheck {
                path: config.runtime.scrcpy_path,
                available: true,
                version: Some(version),
                message: None,
            },
            Err(error) => RuntimeCheck {
                path: config.runtime.scrcpy_path,
                available: false,
                version: None,
                message: Some(error.to_string()),
            },
        },
    }
}

#[tauri::command]
pub fn list_devices(state: State<'_, AppState>) -> AppResult<Vec<DeviceInfo>> {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path);
    adb.list_devices(config.default_device_serial.as_deref())
}

#[tauri::command]
pub fn scan_apps(device_serial: String, state: State<'_, AppState>) -> AppResult<Vec<AppEntry>> {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path);
    adb.scan_apps(&device_serial)
}

#[tauri::command]
pub fn launch_app(request: LaunchRequest, device_display_name: String, state: State<'_, AppState>) -> AppResult<RunningWindow> {
    let config = state.config.lock().clone();
    let adapter = ScrcpyAdapter::new(config.runtime.scrcpy_path);
    state.process_manager.lock().launch(&adapter, request, device_display_name)
}

#[tauri::command]
pub fn list_running_windows(state: State<'_, AppState>) -> Vec<RunningWindow> {
    state.process_manager.lock().list()
}

#[tauri::command]
pub fn close_window(id: String, state: State<'_, AppState>) -> AppResult<()> {
    state.process_manager.lock().close(&id)
}

#[tauri::command]
pub fn close_all_windows(state: State<'_, AppState>) {
    state.process_manager.lock().close_all();
}
```

- [ ] **Step 4: Register state and commands**

Modify `src-tauri/src/lib.rs`:

```rust
pub mod adb;
pub mod commands;
pub mod config;
pub mod error;
pub mod logging;
pub mod models;
pub mod process;
pub mod scrcpy;
pub mod state;

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let project_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

    tauri::Builder::default()
        .manage(state::AppState::new(project_dir))
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::update_config,
            commands::get_runtime_status,
            commands::list_devices,
            commands::scan_apps,
            commands::launch_app,
            commands::list_running_windows,
            commands::close_window,
            commands::close_all_windows,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

- [ ] **Step 5: Build backend and commit**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
git add src-tauri/src
git commit -m "feat: expose tauri backend commands"
```

Expected: tests PASS.

## Task 8: Build Frontend Workbench

**Files:**
- Replace: `app/src/types.ts`
- Replace: `app/src/api.ts`
- Replace: `app/src/App.tsx`
- Replace: `app/src/styles.css`

- [ ] **Step 1: Add frontend DTOs**

Replace `app/src/types.ts`:

```ts
export type RuntimeCheck = {
  path: string;
  available: boolean;
  version?: string | null;
  message?: string | null;
};

export type RuntimeStatus = {
  adb: RuntimeCheck;
  scrcpy: RuntimeCheck;
};

export type DeviceInfo = {
  serial: string;
  displayName: string;
  model?: string | null;
  manufacturer?: string | null;
  state: "connected" | "offline" | "unauthorized";
  isDefault: boolean;
};

export type LaunchProfile = {
  virtualDisplay: {
    width: number;
    height: number;
    dpi?: number | null;
  };
  window: {
    x?: number | null;
    y?: number | null;
    width?: number | null;
    height?: number | null;
  };
  input: {
    mode: "default" | "disabled" | "custom";
    extraArgs: string[];
  };
  audio: {
    enabled: boolean;
  };
  showSystemDecorations: boolean;
  extraScrcpyArgs: string[];
};

export type AppEntry = {
  deviceSerial: string;
  label: string;
  alias?: string | null;
  packageName: string;
  activityName: string;
  favorite: boolean;
  iconCachePath?: string | null;
  launchDefaults: LaunchProfile;
};

export type LaunchRequest = {
  deviceSerial: string;
  packageName: string;
  activityName: string;
  title: string;
  profile: LaunchProfile;
};

export type RunningWindow = {
  id: string;
  deviceSerial: string;
  deviceDisplayName: string;
  packageName: string;
  activityName: string;
  title: string;
  pid: number;
  startedAt: string;
  profile: LaunchProfile;
  state: "starting" | "running" | "exited" | "failed";
};
```

- [ ] **Step 2: Add typed API wrappers**

Replace `app/src/api.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";
import type {
  AppEntry,
  DeviceInfo,
  LaunchRequest,
  RunningWindow,
  RuntimeStatus,
} from "./types";

export function getRuntimeStatus() {
  return invoke<RuntimeStatus>("get_runtime_status");
}

export function listDevices() {
  return invoke<DeviceInfo[]>("list_devices");
}

export function scanApps(deviceSerial: string) {
  return invoke<AppEntry[]>("scan_apps", { deviceSerial });
}

export function launchApp(request: LaunchRequest, deviceDisplayName: string) {
  return invoke<RunningWindow>("launch_app", { request, deviceDisplayName });
}

export function listRunningWindows() {
  return invoke<RunningWindow[]>("list_running_windows");
}

export function closeWindow(id: string) {
  return invoke<void>("close_window", { id });
}

export function closeAllWindows() {
  return invoke<void>("close_all_windows");
}
```

- [ ] **Step 3: Replace App with multi-device workbench**

Replace `app/src/App.tsx` with a compact workbench that:

- Loads runtime status and devices on mount.
- Scans apps per connected device.
- Groups apps by `deviceSerial`.
- Filters apps by search query.
- Launches apps with device display name.
- Lists running windows grouped by device.
- Closes single or all windows.

Use this implementation:

```tsx
import { useEffect, useMemo, useState } from "react";
import {
  closeAllWindows,
  closeWindow,
  getRuntimeStatus,
  launchApp,
  listDevices,
  listRunningWindows,
  scanApps,
} from "./api";
import type { AppEntry, DeviceInfo, RunningWindow, RuntimeStatus } from "./types";

const fallbackProfile = {
  virtualDisplay: { width: 1080, height: 2400, dpi: 420 },
  window: { width: 420, height: 900 },
  input: { mode: "default" as const, extraArgs: [] },
  audio: { enabled: true },
  showSystemDecorations: true,
  extraScrcpyArgs: [],
};

function groupByDevice<T extends { deviceSerial: string }>(items: T[]) {
  return items.reduce<Record<string, T[]>>((groups, item) => {
    groups[item.deviceSerial] = groups[item.deviceSerial] ?? [];
    groups[item.deviceSerial].push(item);
    return groups;
  }, {});
}

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [running, setRunning] = useState<RunningWindow[]>([]);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function refreshAll() {
    setBusy(true);
    setMessage(null);
    try {
      const [runtimeStatus, deviceList, windows] = await Promise.all([
        getRuntimeStatus(),
        listDevices(),
        listRunningWindows(),
      ]);
      setRuntime(runtimeStatus);
      setDevices(deviceList);
      setRunning(windows);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function scanDevice(device: DeviceInfo) {
    setBusy(true);
    setMessage(null);
    try {
      const deviceApps = await scanApps(device.serial);
      setApps((current) => [
        ...current.filter((app) => app.deviceSerial !== device.serial),
        ...deviceApps,
      ]);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function launch(device: DeviceInfo, app: AppEntry) {
    setBusy(true);
    setMessage(null);
    try {
      const window = await launchApp(
        {
          deviceSerial: app.deviceSerial,
          packageName: app.packageName,
          activityName: app.activityName,
          title: app.alias || app.label,
          profile: app.launchDefaults ?? fallbackProfile,
        },
        device.displayName,
      );
      setRunning((current) => {
        const rest = current.filter((item) => item.id !== window.id);
        return [...rest, window];
      });
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function closeOne(id: string) {
    await closeWindow(id);
    setRunning(await listRunningWindows());
  }

  async function closeEverything() {
    await closeAllWindows();
    setRunning([]);
  }

  useEffect(() => {
    refreshAll();
  }, []);

  const deviceMap = useMemo(
    () => Object.fromEntries(devices.map((device) => [device.serial, device])),
    [devices],
  );

  const filteredApps = useMemo(() => {
    const normalized = query.trim().toLowerCase();
    if (!normalized) return apps;
    return apps.filter((app) =>
      [app.label, app.alias ?? "", app.packageName, app.activityName]
        .join(" ")
        .toLowerCase()
        .includes(normalized),
    );
  }, [apps, query]);

  const appsByDevice = groupByDevice(filteredApps);
  const runningByDevice = groupByDevice(running);

  return (
    <main className="workspace">
      <aside className="sidebar">
        <div className="section-header">
          <h1>Scrcpy App Dock</h1>
          <button onClick={refreshAll} disabled={busy}>刷新</button>
        </div>

        <div className="status-grid">
          <StatusRow label="ADB" ok={runtime?.adb.available} detail={runtime?.adb.path} />
          <StatusRow label="scrcpy" ok={runtime?.scrcpy.available} detail={runtime?.scrcpy.version ?? runtime?.scrcpy.path} />
        </div>

        <h2>设备</h2>
        <div className="device-list">
          {devices.map((device) => (
            <button
              key={device.serial}
              className="device-row"
              onClick={() => scanDevice(device)}
              disabled={device.state !== "connected" || busy}
            >
              <strong>{device.displayName}</strong>
              <span>{device.serial}</span>
              <small>{device.state}</small>
            </button>
          ))}
          {devices.length === 0 && <p className="empty">没有检测到设备</p>}
        </div>
      </aside>

      <section className="apps-pane">
        <div className="toolbar">
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索 App、包名或 Activity"
          />
          <button
            onClick={() => devices.filter((device) => device.state === "connected").forEach(scanDevice)}
            disabled={busy || devices.length === 0}
          >
            扫描全部 App
          </button>
        </div>

        {message && <div className="message">{message}</div>}

        {devices.map((device) => (
          <section key={device.serial} className="device-group">
            <div className="group-title">
              <h2>{device.displayName}</h2>
              <span>{device.serial}</span>
            </div>
            <div className="app-list">
              {(appsByDevice[device.serial] ?? []).map((app) => (
                <article key={`${app.deviceSerial}|${app.packageName}|${app.activityName}`} className="app-row">
                  <div className="app-icon">{(app.alias || app.label).slice(0, 1).toUpperCase()}</div>
                  <div className="app-meta">
                    <strong>{app.alias || app.label}</strong>
                    <span>{app.packageName}</span>
                    <small>{app.activityName}</small>
                  </div>
                  <button onClick={() => launch(device, app)} disabled={busy}>启动</button>
                </article>
              ))}
              {(appsByDevice[device.serial] ?? []).length === 0 && (
                <p className="empty">点击设备或“扫描全部 App”加载应用</p>
              )}
            </div>
          </section>
        ))}
      </section>

      <aside className="running-pane">
        <div className="section-header">
          <h2>运行窗口</h2>
          <button onClick={closeEverything} disabled={running.length === 0}>全部关闭</button>
        </div>
        {Object.entries(runningByDevice).map(([serial, windows]) => (
          <section key={serial} className="running-group">
            <h3>{deviceMap[serial]?.displayName ?? serial}</h3>
            {windows.map((window) => (
              <article key={window.id} className="running-row">
                <div>
                  <strong>{window.title}</strong>
                  <span>PID {window.pid}</span>
                </div>
                <button onClick={() => closeOne(window.id)}>关闭</button>
              </article>
            ))}
          </section>
        ))}
        {running.length === 0 && <p className="empty">还没有由本程序启动的窗口</p>}
      </aside>
    </main>
  );
}

function StatusRow({ label, ok, detail }: { label: string; ok?: boolean; detail?: string | null }) {
  return (
    <div className="status-row">
      <span className={ok ? "dot ok" : "dot"} />
      <div>
        <strong>{label}</strong>
        <small>{detail ?? "未检测"}</small>
      </div>
    </div>
  );
}
```

- [ ] **Step 4: Replace styles**

Replace `app/src/styles.css` with:

```css
:root {
  color: #1f2937;
  background: #eef2f6;
  font-family:
    Inter, "Segoe UI", system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
}

* {
  box-sizing: border-box;
}

body {
  margin: 0;
}

button,
input {
  font: inherit;
}

button {
  border: 1px solid #b9c3d0;
  background: #ffffff;
  color: #1f2937;
  border-radius: 6px;
  padding: 7px 10px;
  cursor: pointer;
}

button:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

input {
  width: 100%;
  border: 1px solid #b9c3d0;
  border-radius: 6px;
  padding: 9px 10px;
  background: #ffffff;
}

h1,
h2,
h3,
p {
  margin: 0;
}

.workspace {
  display: grid;
  grid-template-columns: 280px minmax(440px, 1fr) 300px;
  gap: 12px;
  min-height: 100vh;
  padding: 12px;
}

.sidebar,
.apps-pane,
.running-pane {
  background: #ffffff;
  border: 1px solid #d7dee8;
  border-radius: 8px;
  padding: 12px;
  min-width: 0;
}

.section-header,
.toolbar,
.group-title,
.running-row,
.app-row,
.status-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.section-header,
.toolbar,
.group-title {
  justify-content: space-between;
}

.toolbar {
  margin-bottom: 12px;
}

.toolbar button {
  flex: 0 0 auto;
}

.status-grid,
.device-list,
.app-list,
.running-group {
  display: grid;
  gap: 8px;
  margin-top: 10px;
}

.device-row {
  display: grid;
  gap: 2px;
  text-align: left;
}

.device-row span,
.app-meta span,
.running-row span,
.status-row small,
.group-title span,
.app-meta small {
  color: #637083;
  font-size: 12px;
}

.dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: #c2410c;
  flex: 0 0 auto;
}

.dot.ok {
  background: #15803d;
}

.device-group {
  border-top: 1px solid #e2e8f0;
  padding-top: 12px;
  margin-top: 12px;
}

.app-row {
  border: 1px solid #e0e7ef;
  border-radius: 8px;
  padding: 8px;
}

.app-icon {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: 8px;
  background: #dbeafe;
  color: #1e3a8a;
  font-weight: 700;
}

.app-meta {
  display: grid;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.app-meta span,
.app-meta small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.running-row {
  justify-content: space-between;
  border: 1px solid #e0e7ef;
  border-radius: 8px;
  padding: 8px;
}

.running-row div {
  display: grid;
  gap: 2px;
}

.empty,
.message {
  color: #637083;
  font-size: 13px;
  padding: 8px 0;
}

.message {
  color: #991b1b;
}

@media (max-width: 980px) {
  .workspace {
    grid-template-columns: 1fr;
  }
}
```

- [ ] **Step 5: Run frontend checks and commit**

Run:

```powershell
npm run build
git add app
git commit -m "feat: add multi-device workbench ui"
```

Expected: TypeScript and Vite build PASS.

## Task 9: Verify Local Runtime Integration

**Files:**
- Modify only files needed if runtime flags differ from scrcpy v4.0 help output.

- [ ] **Step 1: Verify scrcpy v4.0 flags**

Run:

```powershell
& 'D:\tool\scrcpy-win64-v4.0\scrcpy.exe' --help
```

Expected: help output includes the virtual display options used by `src-tauri/src/scrcpy/mod.rs`.

If the exact flag names differ, update `ScrcpyAdapter::build_args` and the corresponding tests before continuing.

- [ ] **Step 2: Verify adb path**

Run:

```powershell
runtime\adb\adb.exe version
```

If `runtime\adb\adb.exe` does not exist, either copy adb into `runtime/adb/` or update `config/app-dock.json` after first app launch to point at an installed adb.

- [ ] **Step 3: Run all backend tests**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
```

Expected: PASS.

- [ ] **Step 4: Run frontend build**

Run:

```powershell
npm run build
```

Expected: PASS.

- [ ] **Step 5: Run Tauri dev app**

Run:

```powershell
npm run tauri:dev
```

Expected:

- Desktop window opens.
- Runtime status is displayed.
- Connected devices are displayed.
- Scanning apps populates per-device app groups.

- [ ] **Step 6: Manual multi-device validation**

With two Android devices connected:

1. Launch one app from Device A.
2. Launch one app from Device B.
3. Confirm two independent scrcpy windows open.
4. Close Device A's window from the running-window pane.
5. Confirm Device B's window remains open.
6. Click "全部关闭".
7. Confirm all app-launched scrcpy windows close.

- [ ] **Step 7: Commit runtime flag fixes if any**

Run:

```powershell
git status --short
git add src-tauri/src/scrcpy/mod.rs src-tauri/src/tests.rs
git commit -m "fix: align scrcpy flags with local runtime"
```

Expected: commit only if files changed.

## Task 10: Final MVP Review

**Files:**
- Modify: `README.md`

- [ ] **Step 1: Create README**

Create `README.md`:

````markdown
# Scrcpy App Dock

Scrcpy App Dock is a Windows desktop tool for launching apps from real Android devices in independent scrcpy windows.

## Current MVP

- Detect adb and scrcpy.
- List connected Android devices.
- Scan launchable apps per device.
- Launch selected apps with scrcpy.
- Track and close scrcpy processes started by this app.
- Support multiple devices at the same time.

## Runtime

Default scrcpy path:

```text
D:\tool\scrcpy-win64-v4.0\scrcpy.exe
```

Default adb path:

```text
runtime\adb\adb.exe
```

Update `config/app-dock.json` after first launch if your runtime paths differ.

## Development

```powershell
npm install
npm run tauri:dev
```
````

- [ ] **Step 2: Run final checks**

Run:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
```

Expected: both PASS.

- [ ] **Step 3: Commit README**

Run:

```powershell
git add README.md
git commit -m "docs: add mvp usage notes"
```

- [ ] **Step 4: Summarize remaining Phase 2+ work**

Confirm in the final implementation report:

- App icon extraction remains Phase 2.
- Favorites and aliases remain Phase 2 unless implemented early.
- Saved layout restore remains Phase 3.
- SMS/notification reading uses no-install ADB probing only; stable phone-side listener work is outside the current Windows implementation unless separately approved.

## Self-Review

- Spec coverage: Phase 1 requirements are covered by Tasks 1-10. Later-phase features are explicitly excluded from this MVP plan and preserved in the design spec.
- Empty-marker scan: no task uses unresolved-marker or fill-in language. The only conditional step is scrcpy flag correction based on actual local `--help` output, and it states exactly which files and tests to update.
- Type consistency: frontend DTO names use camelCase serde output from Rust models. Backend command names match `app/src/api.ts` invoke calls.
