# Scrcpy App Dock

Scrcpy App Dock is a Windows desktop tool for launching apps from real Android devices in independent scrcpy windows. The code keeps clean adapter boundaries, but the current implementation target is Windows only.

## Current MVP

- Detect adb and scrcpy.
- List connected Android devices.
- Scan launchable apps per device.
- Launch selected apps with scrcpy.
- Track and close scrcpy processes started by this app.
- Support multiple devices at the same time.
- Save favorites, aliases, launch defaults, and layouts.
- Try to read current notification text through ADB and show it temporarily for copying.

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

Do not install extra system dependencies without confirming what they are for first.

## SMS / Notification Reading

The current Windows version does not install anything on the phone.

Notification reading is best-effort only:

- The desktop app runs `adb shell dumpsys notification --noredact` for the selected device.
- If the phone exposes readable notification title/text, the app shows the full text in the `短信/通知` panel.
- If Android or the phone ROM redacts or hides notification content, the app shows that no readable content was found.
- Messages are kept in memory only. They are not written to config or logs.

Stable Android notification forwarding normally requires a phone-side notification listener app. That is intentionally outside the current implementation because the current boundary is phone no-install.
