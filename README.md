# Scrcpy App Dock

Scrcpy App Dock is a Windows desktop tool for launching apps from real Android devices in independent scrcpy windows. The code keeps clean adapter boundaries, but the current implementation target is Windows only.

## Current MVP

- Detect adb and scrcpy.
- List connected Android devices.
- Automatically scan launchable apps per device.
- Use Android SDK `aapt` to cache app names and icons when available.
- Launch selected apps with scrcpy. New scans use the device `wm size` / `wm density` as the default virtual-display size, and open a scaled desktop window.
- Track and close scrcpy processes started by this app.
- Support multiple devices at the same time.
- Save favorites, aliases, launch defaults, and layouts.
- Automatically try to read current notification text through ADB and show it temporarily for copying.

## Runtime

Default scrcpy path:

```text
D:\tool\scrcpy-win64-v4.0\scrcpy.exe
```

Default adb path:

```text
D:\tool\scrcpy-win64-v4.0\adb.exe
```

Default aapt path:

```text
C:\Users\obuw\AppData\Local\Android\Sdk\build-tools\35.0.0\aapt.exe
```

Use the settings panel after first launch if your runtime paths differ.

## Development

```powershell
npm install
npm run tauri:dev
```

To build only the Windows executable:

```powershell
npm run tauri:build:exe
```

The executable is written to:

```text
src-tauri\target\release\scrcpy-app-dock.exe
```

Installer bundles are not built by default. Only run Tauri bundling when an installer is explicitly needed.

Do not install extra system dependencies without confirming what they are for first.

## SMS / Notification Reading

The current Windows version does not install anything on the phone.

Notification reading is best-effort only:

- The desktop app periodically runs `adb shell dumpsys notification --noredact` for connected devices.
- If the phone exposes readable notification title/text, the app shows the full text in the `短信/通知` panel.
- If Android or the phone ROM redacts or hides notification content, the app shows that no readable content was found.
- Messages are kept in memory only. They are not written to config or logs.

Stable Android notification forwarding normally requires a phone-side notification listener app. That is intentionally outside the current implementation because the current boundary is phone no-install.
