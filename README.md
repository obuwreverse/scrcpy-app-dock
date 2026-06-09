# Scrcpy App Dock

在 Windows 桌面上为每台连接的 Android 设备提供一个应用启动面板。点击 App 即可在独立 scrcpy 窗口中打开，窗口位置和大小自动记忆。

![screenshot]()

## 功能

- **一键启动**：设备上的所有可启动 App 以网格排列，点击即开
- **独立窗口**：每个 App 运行在独立的 scrcpy 虚拟显示器中，互不干扰
- **位置记忆**：拖拽、调整窗口大小后自动保存，下次启动恢复原样
- **收藏 & 改名**：常用 App 置顶收藏，自定义显示名称
- **布局保存**：将当前所有窗口的位置保存为布局，一键恢复
- **图标自动获取**：通过设备端轻量 ContentProvider 拉取 App 图标和中文名
- **设备管理**：支持多设备切换，USB / WiFi 连接均可
- **日志面板**：底部日志显示当前操作和 scrcpy 启动命令
- **电量显示**：左上角实时显示设备电量
- **帧率 / 编码设置**：支持 H.265、帧率限制等性能优化

## 环境要求

- Windows 10/11
- [scrcpy 4.0+](https://github.com/Genymobile/scrcpy)
- [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools) (adb)
- 已开启 USB 调试的 Android 设备

## 快速开始

```bash
# 安装依赖
npm install

# 开发模式
npm run tauri:dev

# 生产构建
npm run tauri:build
```

首次运行需在设置中配置 adb 和 scrcpy 路径。

## 使用说明

1. 连接 Android 设备（USB 或 WiFi），确保 `adb devices` 能看到
2. 启动 App Dock，右上角点击 **扫描设备**
3. App 列表出现后，点击任意 App 即可在独立窗口中打开
4. 右键 App 图标可改名、收藏、刷新图标
5. 右侧栏可保存/恢复窗口布局
6. Alt+↑/↓ 控制当前 scrcpy 窗口的媒体音量

## 项目结构

```
├── src-tauri/        # Rust 后端
├── app/              # React 前端
├── helper-apk/       # Android 桥接 APK 源码
└── package.json
```

详见 [AGENTS.md](./AGENTS.md)。

## License

MIT
