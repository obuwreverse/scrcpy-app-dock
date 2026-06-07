# 本次改动结论

## 改了 4 个文件，新增 87 行，删除 8 行，24 个测试全过，release exe 已编译

---

## 改动 1：`scan_apps` 不再阻塞

**文件**: `src-tauri/src/commands/mod.rs` (90-160 行)

之前 `scan_apps` 里调用 `adb.enrich_apps_with_apk_metadata`，对每个 App 逐个拉 APK 提取图标，79 个 App 串行跑完才返回，导致前端卡死在"正在同步"。

现在去掉了这段调用，`scan_apps` 只做：
1. ADB 扫包名（毫秒级）
2. 从 config 缓存恢复 label + iconCachePath
3. 标记 favorite
4. 立即返回

---

## 改动 2：新增 `enrich_app_apk` Rust 命令

**文件**: `src-tauri/src/commands/mod.rs` (162-218 行)
**文件**: `src-tauri/src/lib.rs` (35 行，注册命令)

新的 Tauri 命令，前端逐个调用，每次只刷新一个 App：
1. 如果已有图标缓存，立即返回
2. 否则调用 `enrich_apps_with_apk_metadata` 拉 APK 提取图标+名称
3. 提取结果写入 config 缓存

---

## 改动 3：前端异步逐个刷新

**文件**: `app/src/api.ts` (33-35 行，新增 `enrichAppApk` 函数)
**文件**: `app/src/App.tsx` (8 行导入, 194-208 行)

`scanConnectedDevices` 在 `scanApps` 返回后：
1. 立刻展示所有 App（有缓存的带图标，没缓存的显示包名首字母）
2. 遍历没有 `iconCachePath` 的 App，逐个调 `enrichAppApk`
3. 每完成一个，React 实时更新该 App 的 label 和图标

---

## 当前流程总结

```
启动 → loadConfig (读缓存) → refreshAll:
  1. ADB 扫描设备
  2. scanApps → 返回包名 + 缓存数据 → 立刻展示全部 App
  3. 过滤出无 iconCachePath 的 App
  4. 逐个 enrichAppApk → APK 提取 → UI 逐一亮起来
```

- 有缓存的 App：秒开，直接显示图标
- 新 App：逐个拉 APK，用户可以看到正在"亮起来"
- 页面不会卡死

---

## 未改动但之前保留的功能

- aapt 路径在 config 里，默认从 `%LOCALAPPDATA%\Android\Sdk\build-tools\35.0.0\aapt.exe`
- 设置页面有 ADB/scrcpy/aapt 路径输入框
- 图标缓存目录 `app-metadata/{package_name}/`
- 去掉 prettifyPackageName 截断
- 提示条改为底部 toast
- USB/无线 device serial 规范化合并

---

## 4 个改动文件

| 文件 | 改动 |
|------|------|
| `src-tauri/src/commands/mod.rs` | 去掉 scan_apps 里的阻塞调用，新增 enrich_app_apk 命令 |
| `src-tauri/src/lib.rs` | 注册 enrich_app_apk 到 invoke_handler |
| `app/src/api.ts` | 新增 enrichAppApk 前端调用函数 |
| `app/src/App.tsx` | scanConnectedDevices 里逐个 refresh 没图标的 App |
