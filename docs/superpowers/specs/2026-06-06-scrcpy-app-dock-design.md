# Scrcpy App Dock Design

## Summary

Scrcpy App Dock is a Windows desktop manager for launching real Android phone apps as separate desktop windows. It uses ADB and scrcpy as external runtimes and does not modify, fork, or embed scrcpy source code. The code may keep adapter boundaries for future platforms, but the current implementation target is Windows only.

The final product keeps all requested capabilities: multi-device support, app scanning, app labels and icons, independent scrcpy virtual-display windows, multiple apps in parallel, saved layouts, layout restore, managed process shutdown, local JSON configuration, logs, and temporary SMS/notification display when available through approved no-install mechanisms. Delivery is phased so the highest-risk technical path is verified first.

## Goals

- Connect one or more real Android devices through ADB.
- Show each connected device with serial number, friendly name, and connection state.
- Scan launchable apps per device and display them grouped by device.
- Launch an app from a selected device in an independent scrcpy virtual-display window.
- Allow apps from different devices to run at the same time, even when package names match.
- Track all scrcpy processes started by this app and close them individually or in groups.
- Store configuration in human-readable local JSON files.
- Keep all adb and scrcpy command construction inside dedicated adapter layers.
- Let scrcpy be replaced externally without changing the main application code.
- Reserve a notification-reading subsystem for SMS/notification text that works without installing anything on the phone in the current Windows version.

## Non-Goals

- This is not an Android emulator.
- This is not a Phone Link plugin.
- This is not a scrcpy fork.
- It does not require root.
- It does not modify Android system software.
- It does not depend on vendor allowlists or preinstalled phone integration services.
- The current version does not implement macOS/Linux support.

## Recommended Delivery Strategy

The recommended strategy is an end-to-end Windows MVP with clean internal boundaries.

The MVP must produce a real usable loop:

1. Detect adb and scrcpy.
2. List connected Android devices.
3. Scan launcher apps per device.
4. Launch an app in a scrcpy virtual-display window.
5. Run apps from multiple devices at the same time.
6. Track and close launched scrcpy processes.
7. Persist basic config and write logs.

This keeps the project honest: the most important user promise is that real phone apps can be opened as desktop windows. UI polish, app icon extraction, saved layout restore, and notification forwarding remain in scope, but they should not block verification of the core window-launching path.

## Architecture

The application uses Tauri for the desktop shell.

The frontend renders the workbench UI and calls Tauri commands. The Rust backend owns all system integration: adb invocation, scrcpy invocation, process management, JSON config, logging, and Phase 5 platform-specific window management.

Proposed structure:

```text
scrcpy-app-dock/
├─ app/
│  └─ desktop frontend
├─ src-tauri/
│  ├─ src/
│  │  ├─ adb/
│  │  ├─ scrcpy/
│  │  ├─ config/
│  │  ├─ process/
│  │  ├─ layout/
│  │  ├─ notification/
│  │  └─ commands/
├─ runtime/
│  ├─ adb/
│  └─ scrcpy/
├─ config/
├─ logs/
└─ docs/
```

### Frontend

The frontend is a workbench, not a landing page.

It shows:

- A device/status area with adb status, scrcpy status, connected devices, and default device.
- An app search field.
- App lists grouped by device.
- Favorites grouped by device.
- Running windows grouped by device.
- Layout save and restore controls.
- A settings page for adb path, scrcpy path, runtime checks, defaults, and extra scrcpy args.

The frontend must not assemble adb or scrcpy command lines.

### Backend Commands

Tauri commands expose task-level APIs:

- `get_runtime_status`
- `list_devices`
- `scan_apps`
- `launch_app`
- `list_running_windows`
- `close_window`
- `close_all_windows`
- `save_layout`
- `restore_layout`
- `get_config`
- `update_config`

Commands exchange structured request and response objects with the frontend.

### ADB Adapter

The adb adapter owns all adb calls and parsing.

Responsibilities:

- Resolve adb executable path.
- Check adb availability.
- List connected devices.
- Read device properties for friendly display names.
- Scan launchable apps.
- Parse app package and launcher activity.
- In Phase 2, extract app labels and icons where practical and cache the result locally.

Every adb call must include `-s <deviceSerial>` when operating on a specific device.

Initial app scanning should prefer launcher-intent queries, with output parsers isolated for device/version differences:

```text
adb -s <serial> shell cmd package query-activities --brief \
  -a android.intent.action.MAIN \
  -c android.intent.category.LAUNCHER
```

If the target device output is incompatible, the adapter can fall back to:

```text
adb -s <serial> shell pm query-intent-activities \
  -a android.intent.action.MAIN \
  -c android.intent.category.LAUNCHER
```

### Scrcpy Adapter

The scrcpy adapter owns all scrcpy knowledge.

Responsibilities:

- Resolve scrcpy executable path.
- Detect scrcpy version.
- Determine whether the configured version supports virtual displays.
- Build launch commands from structured launch requests.
- Apply Windows path quoting and platform-specific executable naming.
- Add device selection with `-s <deviceSerial>`.
- Apply virtual display, window, input, audio, title, and extra-arg settings.
- Keep scrcpy version-specific argument changes local to this adapter.

The current known external runtime is:

```text
D:\tool\scrcpy-win64-v4.0
```

The first implementation should verify the actual `scrcpy --help` output on that runtime before finalizing exact virtual-display flags.

### Process Manager

The process manager tracks only scrcpy processes started by this application.

Responsibilities:

- Spawn scrcpy processes through the scrcpy adapter.
- Store running process metadata.
- Prevent duplicate launches for the same device/app key.
- Close a single window.
- Close all windows.
- Close windows associated with a saved layout.
- Detect process exit and update UI state.
- Optionally ask on app exit whether to close launched windows.

The duplicate key must include device identity:

```text
deviceSerial + packageName + activityName
```

This allows:

- Device A / WeChat and Device B / WeChat to run simultaneously.
- Device A / WeChat to avoid accidental duplicate launch.
- Device B / WeChat to be managed and closed independently.

If reliable OS-level window focusing is not available in MVP, duplicate launch can show "already running" instead of opening a second process.

### Config Manager

Configuration is stored in human-readable JSON.

Initial shape:

```json
{
  "runtime": {
    "adbPath": "runtime/adb/adb.exe",
    "scrcpyPath": "D:\\tool\\scrcpy-win64-v4.0\\scrcpy.exe"
  },
  "defaultDeviceSerial": null,
  "devices": {},
  "favorites": [],
  "layouts": [],
  "defaults": {
    "virtualDisplay": {
      "width": 1080,
      "height": 2400,
      "dpi": 420
    },
    "window": {
      "width": 420,
      "height": 900
    },
    "input": {
      "mode": "default"
    },
    "audio": {
      "enabled": true
    },
    "showSystemDecorations": true,
    "extraScrcpyArgs": []
  }
}
```

Device-specific app cache example:

```json
{
  "devices": {
    "SERIAL_A": {
      "displayName": "Meizu 21 Pro",
      "apps": {
        "com.tencent.mm/.ui.LauncherUI": {
          "label": "WeChat",
          "alias": null,
          "packageName": "com.tencent.mm",
          "activityName": ".ui.LauncherUI",
          "favorite": true,
          "iconCachePath": null
        }
      }
    }
  }
}
```

### Layout Manager

Layouts are collections of device/app/window launch profiles.

Each layout item includes:

- Device serial.
- Package name.
- Activity name.
- Window title.
- Virtual display parameters.
- Window position and size.
- Input settings.
- Audio settings.
- System decoration setting.
- Extra scrcpy args.

Restore behavior:

- If a referenced device is connected, restore that item.
- If a device is missing, skip that item and report it clearly.
- If some devices are missing, continue restoring available devices.
- If an app is already running for a device/app key, reuse or report already running.

### Notification Forwarding

SMS/notification reading is a separate subsystem.

The desktop requirement is:

- Temporarily show readable SMS/notification content.
- Make the full message easy to copy.
- Do not persist notification content.
- Logs must not store notification bodies.

Current Windows implementation constraint:

- Do not install anything on the phone.
- Try ADB-based probing of notification sources, specifically `adb shell dumpsys notification --noredact`.
- If Android or the phone ROM redacts notification content, report that no readable content is available in no-install mode.
- Stable phone-side notification listener work is explicitly outside the current implementation unless separately approved.

## Core Data Types

```ts
type DeviceInfo = {
  serial: string
  displayName: string
  model?: string
  manufacturer?: string
  state: "connected" | "offline" | "unauthorized"
  isDefault: boolean
}

type AppEntry = {
  deviceSerial: string
  label: string
  alias?: string
  packageName: string
  activityName: string
  favorite: boolean
  iconCachePath?: string
  launchDefaults: LaunchProfile
}

type LaunchProfile = {
  virtualDisplay: {
    width: number
    height: number
    dpi?: number
  }
  window: {
    x?: number
    y?: number
    width?: number
    height?: number
  }
  input: {
    mode: "default" | "disabled" | "custom"
    extraArgs?: string[]
  }
  audio: {
    enabled: boolean
  }
  showSystemDecorations: boolean
  extraScrcpyArgs: string[]
}

type LaunchRequest = {
  deviceSerial: string
  packageName: string
  activityName: string
  title: string
  profile: LaunchProfile
}

type RunningWindow = {
  id: string
  deviceSerial: string
  deviceDisplayName: string
  packageName: string
  activityName: string
  title: string
  pid: number
  startedAt: string
  profile: LaunchProfile
  state: "starting" | "running" | "exited" | "failed"
}
```

## MVP User Flow

1. User opens the desktop app.
2. The app loads JSON config.
3. The backend checks adb and scrcpy.
4. The backend lists connected Android devices.
5. The UI shows all connected devices.
6. User refreshes or scans apps.
7. The backend queries launchable apps per selected or all connected devices.
8. The UI displays apps grouped by device.
9. User clicks launch on an app under Device A.
10. The backend builds a scrcpy command with `-s SERIAL_A`.
11. The process manager spawns scrcpy and records the process.
12. User clicks launch on an app under Device B.
13. The backend builds a separate scrcpy command with `-s SERIAL_B`.
14. Both windows run simultaneously and are tracked independently.
15. User closes one running window from the app.
16. The process manager terminates only that scrcpy process.

## UI Design

The main screen is a dense desktop utility workbench.

### Left Area

- ADB status.
- scrcpy status and version.
- Connected device list.
- Default device marker.
- Scan devices button.
- Scan apps button.

### Center Area

- App search input.
- Favorites grouped by device.
- App list grouped by device.
- Each app item:
  - Cached icon when available; deterministic app-initial fallback in MVP.
  - Label or alias.
  - Package name.
  - Collapsible activity name.
  - Launch button.
  - Favorite button.
  - Add to layout button.

### Right Area

- Running windows grouped by device.
- Close single window button.
- Close all windows button.
- Layout list.
- Save current layout button.
- Restore layout button.
- Close layout windows button.

### Settings

- ADB path.
- scrcpy path.
- Detect adb button.
- Detect scrcpy button.
- scrcpy version display.
- Default device.
- Default virtual display width, height, and dpi.
- Default window width, height, x, and y.
- Audio enabled setting.
- System decorations setting.
- Extra scrcpy args.

## Phases

### Phase 1: Windows MVP

Implement:

- Tauri shell.
- Runtime path config.
- ADB status check.
- scrcpy status and version check.
- Multi-device scan.
- Per-device launchable app scan.
- App list grouped by device.
- Launch independent scrcpy virtual-display windows.
- Simultaneous windows across devices.
- Process tracking.
- Close single and all windows.
- Local JSON config.
- Basic logs.

Success criteria:

- Device A and Device B can both be connected.
- The UI displays apps grouped by device.
- User can open one app from Device A and one app from Device B at the same time.
- Closing Device A's app does not close Device B's app.
- Duplicate launch of the same device/app key does not create an uncontrolled duplicate process.

### Phase 2: App Experience

Implement:

- Better app label extraction.
- App icon extraction and local cache.
- User aliases.
- Favorites.
- Search improvements.
- Per-app default launch profile.

### Phase 3: Layouts

Implement:

- Save current running windows as a layout.
- Restore layout.
- Close all windows belonging to a layout.
- Handle missing devices during restore.
- Persist layout-specific window and virtual display parameters.

### Phase 4: No-Install SMS/Notification Reading

Implement after technical validation:

- Use verified ADB notification probing only.
- Desktop temporary notification display.
- Copy full message action.
- No persistent storage of message content.
- Redacted logs.

### Phase 5: Future Platform and Window Enhancements

Implement:

- Future platform runtime path conventions, only if requested.
- Platform-specific process handling.
- Platform-specific window focusing and management.
- Optional native window positioning improvements beyond scrcpy flags.

## Risks and Open Technical Checks

- Exact scrcpy v4.0 virtual-display flags must be verified from local `scrcpy --help`.
- Some Android versions may format launcher activity query output differently.
- App icon extraction via ADB can be slow and may require caching.
- Launching a specific app directly into a new virtual display may need device-specific validation.
- OS-level window focusing for duplicate launches may require platform-specific APIs.
- SMS/notification content cannot be assumed available through ADB; the current implementation must fail clearly when no-install access is blocked or redacted.

## Testing Strategy

MVP tests should cover:

- Parsing `adb devices` output.
- Parsing launcher app query output variants.
- Config load/save defaults.
- Building scrcpy command arguments from `LaunchRequest`.
- Process manager duplicate-key behavior.
- Multi-device keys for same package/activity.

Manual validation should cover:

- ADB detection.
- scrcpy version detection.
- Meizu 21 Pro connection.
- Multi-device connection if another device is available.
- Launching one app from one device.
- Launching apps from two devices simultaneously.
- Closing one app without affecting the other.
- Restarting the desktop app with existing config.

## Acceptance Criteria

The first releasable MVP is accepted when:

- The app runs on Windows.
- The configured adb path can be checked from settings.
- The configured scrcpy path and version can be checked from settings.
- Connected devices are listed with serial and friendly name when available.
- Apps are shown grouped by device.
- Clicking launch starts a scrcpy virtual-display window for the selected device/app.
- Apps from different devices can run at the same time.
- Running windows are listed by device.
- A single running window can be closed without closing unrelated windows.
- All app-launched windows can be closed.
- Config persists to readable JSON.
- Logs are written under `logs/`.
