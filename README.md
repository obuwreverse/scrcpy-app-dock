# Scrcpy App Dock

Scrcpy App Dock is a Windows-first desktop tool for launching apps from real Android devices in independent scrcpy windows.

## Current MVP

- Detect adb and scrcpy.
- List connected Android devices.
- Scan launchable apps per device.
- Launch selected apps with scrcpy.
- Track and close scrcpy processes started by this app.
- Support multiple devices at the same time.
- Save favorites, aliases, launch defaults, and layouts.
- Show temporary SMS messages forwarded by the Android companion.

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

## SMS Forwarding

The desktop app starts a local SMS bridge on:

```text
http://127.0.0.1:27183/sms
```

The Android companion source lives in `android-companion/`.

Usage:

1. Build and install the companion APK on the phone.
2. Open the companion and grant notification access.
3. In Scrcpy App Dock, click `配置 ... 短信桥接` for that device.
4. Incoming SMS-like notification text appears in the desktop `短信` panel.
5. Click `复制` to copy the whole SMS body.

The desktop app keeps SMS messages in memory only. It does not write SMS content to config or logs.
