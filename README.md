# Scrcpy App Dock

Scrcpy App Dock is a Windows-first desktop tool for launching apps from real Android devices in independent scrcpy windows.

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
D:\tool\scrcpy-win64-v4.0\adb.exe
```

Use the settings panel after first launch if your runtime paths differ.

## Development

```powershell
npm install
npm run tauri:dev
```
