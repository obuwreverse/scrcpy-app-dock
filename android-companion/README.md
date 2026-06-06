# Scrcpy App Dock Companion

This Android companion app forwards SMS-like notification text to the desktop app.

Flow:

1. Install this app on the Android device.
2. Open it and enable notification access.
3. In Scrcpy App Dock, click "配置 ... 短信桥接" for the device.
4. ADB configures reverse TCP for `127.0.0.1:27183`.
5. The companion POSTs SMS notification text to the desktop bridge.

The companion does not store SMS content. The desktop app keeps messages in memory only.

Build from a machine with Android SDK and Gradle available:

```powershell
cd android-companion
gradle :app:assembleDebug
```

Install:

```powershell
adb install app\build\outputs\apk\debug\app-debug.apk
```
