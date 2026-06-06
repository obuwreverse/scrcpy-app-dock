import { useEffect, useMemo, useRef, useState } from "react";
import {
  closeAllWindows,
  closeWindow,
  clearSmsMessages,
  deleteLayout,
  getConfig,
  getRuntimeStatus,
  listSmsMessages,
  launchApp,
  listDevices,
  listRunningWindows,
  readDeviceNotifications,
  restoreLayout,
  saveLayout,
  scanApps,
  updateConfig,
} from "./api";
import type {
  AppConfig,
  AppEntry,
  CachedAppConfig,
  DeviceInfo,
  FavoriteAppKey,
  LayoutConfig,
  RunningWindow,
  RuntimeStatus,
  SmsMessage,
} from "./types";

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

function appConfigKey(app: Pick<AppEntry, "packageName" | "activityName">) {
  return `${app.packageName}/${app.activityName}`;
}

function favoriteKey(app: Pick<AppEntry, "deviceSerial" | "packageName" | "activityName">) {
  return `${app.deviceSerial}|${app.packageName}|${app.activityName}`;
}

function favoriteToKey(favorite: FavoriteAppKey) {
  return `${favorite.deviceSerial}|${favorite.packageName}|${favorite.activityName}`;
}

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [adbPath, setAdbPath] = useState("");
  const [scrcpyPath, setScrcpyPath] = useState("");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [running, setRunning] = useState<RunningWindow[]>([]);
  const [smsMessages, setSmsMessages] = useState<SmsMessage[]>([]);
  const [query, setQuery] = useState("");
  const [layoutName, setLayoutName] = useState("常用布局");
  const [busy, setBusy] = useState(false);
  const [autoReadNotifications, setAutoReadNotifications] = useState(true);
  const [message, setMessage] = useState<string | null>(null);
  const notificationPollInFlight = useRef(false);

  async function refreshAll() {
    setBusy(true);
    setMessage(null);
    try {
      const [runtimeStatus, deviceList, windows, messages] = await Promise.all([
        getRuntimeStatus(),
        listDevices(),
        listRunningWindows(),
        listSmsMessages(),
      ]);
      setRuntime(runtimeStatus);
      setDevices(deviceList);
      setRunning(windows);
      setSmsMessages(messages);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function loadConfig() {
    const nextConfig = await getConfig();
    setConfig(nextConfig);
    setAdbPath(nextConfig.runtime.adbPath);
    setScrcpyPath(nextConfig.runtime.scrcpyPath);
  }

  async function saveRuntimeConfig() {
    if (!config) return;
    setBusy(true);
    setMessage(null);
    try {
      const nextConfig = await updateConfig({
        ...config,
        runtime: {
          adbPath: adbPath.trim(),
          scrcpyPath: scrcpyPath.trim(),
        },
      });
      setConfig(nextConfig);
      setRuntime(await getRuntimeStatus());
      setMessage("运行时路径已保存");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  function updateDefaultProfile(
    patch: Partial<AppConfig["defaults"]>,
  ) {
    if (!config) return;
    setConfig({
      ...config,
      defaults: {
        ...config.defaults,
        ...patch,
      },
    });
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

  async function readNotifications(device: DeviceInfo) {
    setBusy(true);
    setMessage(null);
    try {
      const messages = await readDeviceNotifications(device.serial);
      setSmsMessages(await listSmsMessages());
      setMessage(
        messages.length > 0
          ? `已读取 ${messages.length} 条当前通知`
          : "当前设备没有暴露可读取的通知内容",
      );
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function updateAppConfig(
    app: AppEntry,
    patch: Partial<Pick<CachedAppConfig, "alias" | "favorite">>,
    favoriteOverride?: boolean,
  ) {
    if (!config) return;

    const key = appConfigKey(app);
    const nextFavorite = favoriteOverride ?? patch.favorite ?? app.favorite;
    const currentDevice = config.devices[app.deviceSerial] ?? {
      displayName: deviceMap[app.deviceSerial]?.displayName ?? app.deviceSerial,
      apps: {},
    };
    const currentApp = currentDevice.apps[key];
    const nextCachedApp: CachedAppConfig = {
      label: currentApp?.label ?? app.label,
      alias: patch.alias !== undefined ? patch.alias : currentApp?.alias ?? app.alias ?? null,
      packageName: app.packageName,
      activityName: app.activityName,
      favorite: nextFavorite,
      iconCachePath: currentApp?.iconCachePath ?? app.iconCachePath ?? null,
    };

    const targetFavoriteKey = favoriteKey(app);
    const remainingFavorites = config.favorites.filter(
      (favorite) => favoriteToKey(favorite) !== targetFavoriteKey,
    );
    const nextFavorites = nextFavorite
      ? [
          ...remainingFavorites,
          {
            deviceSerial: app.deviceSerial,
            packageName: app.packageName,
            activityName: app.activityName,
          },
        ]
      : remainingFavorites;

    const nextConfig = await updateConfig({
      ...config,
      devices: {
        ...config.devices,
        [app.deviceSerial]: {
          ...currentDevice,
          apps: {
            ...currentDevice.apps,
            [key]: nextCachedApp,
          },
        },
      },
      favorites: nextFavorites,
    });

    setConfig(nextConfig);
    setApps((current) =>
      current.map((item) =>
        favoriteKey(item) === targetFavoriteKey
          ? {
              ...item,
              alias: nextCachedApp.alias,
              favorite: nextFavorite,
            }
          : item,
      ),
    );
  }

  async function toggleFavorite(app: AppEntry) {
    setBusy(true);
    setMessage(null);
    try {
      await updateAppConfig(app, { favorite: !app.favorite }, !app.favorite);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function editAlias(app: AppEntry) {
    const nextAlias = window.prompt("设置 App 别名", app.alias ?? app.label);
    if (nextAlias === null) return;
    setBusy(true);
    setMessage(null);
    try {
      await updateAppConfig(app, { alias: nextAlias.trim() || null });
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
          profile: app.launchDefaults ?? config?.defaults ?? fallbackProfile,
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

  async function saveCurrentLayout() {
    if (!config || running.length === 0) return;
    setBusy(true);
    setMessage(null);
    try {
      const layout = await saveLayout(layoutName.trim() || "常用布局", running);
      setConfig({
        ...config,
        layouts: [...config.layouts, layout],
      });
      setMessage(`已保存布局：${layout.name}`);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function restoreSavedLayout(layout: LayoutConfig) {
    setBusy(true);
    setMessage(null);
    try {
      const windows = await restoreLayout(layout.id, devices);
      setRunning((current) => {
        const byId = new Map(current.map((window) => [window.id, window]));
        for (const window of windows) byId.set(window.id, window);
        return [...byId.values()];
      });
      setMessage(`已恢复 ${windows.length} 个窗口`);
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function removeLayout(layout: LayoutConfig) {
    if (!config) return;
    setBusy(true);
    setMessage(null);
    try {
      await deleteLayout(layout.id);
      setConfig({
        ...config,
        layouts: config.layouts.filter((item) => item.id !== layout.id),
      });
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function closeLayoutWindows(layout: LayoutConfig) {
    const layoutKeys = new Set(
      layout.items.map((item) => `${item.deviceSerial}|${item.packageName}`),
    );
    const targets = running.filter((window) =>
      layoutKeys.has(`${window.deviceSerial}|${window.packageName}`),
    );

    for (const window of targets) {
      await closeWindow(window.id);
    }
    setRunning(await listRunningWindows());
  }

  async function clearSmsInbox() {
    await clearSmsMessages();
    setSmsMessages([]);
  }

  async function copySms(body: string) {
    await navigator.clipboard.writeText(body);
    setMessage("短信已复制");
  }

  useEffect(() => {
    loadConfig().catch((error) => setMessage(String(error)));
    refreshAll();
  }, []);

  useEffect(() => {
    if (!autoReadNotifications) return;
    const connectedDevices = devices.filter((device) => device.state === "connected");
    if (connectedDevices.length === 0) return;

    let cancelled = false;
    async function pollNotifications() {
      if (notificationPollInFlight.current) return;
      notificationPollInFlight.current = true;
      try {
        const results = await Promise.allSettled(
          connectedDevices.map((device) => readDeviceNotifications(device.serial)),
        );
        const newCount = results.reduce(
          (count, result) => count + (result.status === "fulfilled" ? result.value.length : 0),
          0,
        );
        if (!cancelled && newCount > 0) {
          setSmsMessages(await listSmsMessages());
        }
      } finally {
        notificationPollInFlight.current = false;
      }
    }

    void pollNotifications();
    const timer = window.setInterval(() => void pollNotifications(), 5000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [autoReadNotifications, devices]);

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
  const favoriteAppsByDevice = groupByDevice(apps.filter((app) => app.favorite));
  const runningByDevice = groupByDevice(running);

  return (
    <main className="workspace">
      <aside className="sidebar">
        <div className="section-header">
          <h1>Scrcpy App Dock</h1>
          <button onClick={refreshAll} disabled={busy}>
            刷新
          </button>
        </div>

        <div className="status-grid">
          <StatusRow label="ADB" ok={runtime?.adb.available} detail={runtime?.adb.path} />
          <StatusRow
            label="scrcpy"
            ok={runtime?.scrcpy.available}
            detail={runtime?.scrcpy.version ?? runtime?.scrcpy.path}
          />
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
              <small>
                {device.state}
                {device.display
                  ? ` · ${device.display.width}x${device.display.height}/${device.display.dpi ?? "dpi"}`
                  : ""}
              </small>
            </button>
          ))}
          {devices.length === 0 && <p className="empty">没有检测到设备</p>}
        </div>
        {devices
          .filter((device) => device.state === "connected")
          .map((device) => (
            <button
              key={`sms-${device.serial}`}
              onClick={() => readNotifications(device)}
              disabled={busy}
            >
              读取 {device.displayName} 通知
            </button>
          ))}

        <section className="settings-box">
          <h2>设置</h2>
          <label>
            <span>ADB 路径</span>
            <input
              value={adbPath}
              onChange={(event) => setAdbPath(event.target.value)}
              placeholder="D:\\tool\\scrcpy-win64-v4.0\\adb.exe"
            />
          </label>
          <label>
            <span>scrcpy 路径</span>
            <input
              value={scrcpyPath}
              onChange={(event) => setScrcpyPath(event.target.value)}
              placeholder="D:\\tool\\scrcpy-win64-v4.0\\scrcpy.exe"
            />
          </label>
          <div className="settings-grid">
            <label>
              <span>虚拟宽度</span>
              <input
                type="number"
                value={config?.defaults.virtualDisplay.width ?? 1080}
                onChange={(event) =>
                  updateDefaultProfile({
                    virtualDisplay: {
                      ...(config?.defaults.virtualDisplay ?? fallbackProfile.virtualDisplay),
                      width: Number(event.target.value) || 1080,
                    },
                  })
                }
              />
            </label>
            <label>
              <span>虚拟高度</span>
              <input
                type="number"
                value={config?.defaults.virtualDisplay.height ?? 2400}
                onChange={(event) =>
                  updateDefaultProfile({
                    virtualDisplay: {
                      ...(config?.defaults.virtualDisplay ?? fallbackProfile.virtualDisplay),
                      height: Number(event.target.value) || 2400,
                    },
                  })
                }
              />
            </label>
            <label>
              <span>DPI</span>
              <input
                type="number"
                value={config?.defaults.virtualDisplay.dpi ?? 420}
                onChange={(event) =>
                  updateDefaultProfile({
                    virtualDisplay: {
                      ...(config?.defaults.virtualDisplay ?? fallbackProfile.virtualDisplay),
                      dpi: Number(event.target.value) || null,
                    },
                  })
                }
              />
            </label>
            <label>
              <span>窗口宽度</span>
              <input
                type="number"
                value={config?.defaults.window.width ?? 420}
                onChange={(event) =>
                  updateDefaultProfile({
                    window: {
                      ...(config?.defaults.window ?? fallbackProfile.window),
                      width: Number(event.target.value) || null,
                    },
                  })
                }
              />
            </label>
            <label>
              <span>窗口高度</span>
              <input
                type="number"
                value={config?.defaults.window.height ?? 900}
                onChange={(event) =>
                  updateDefaultProfile({
                    window: {
                      ...(config?.defaults.window ?? fallbackProfile.window),
                      height: Number(event.target.value) || null,
                    },
                  })
                }
              />
            </label>
            <label>
              <span>输入模式</span>
              <select
                value={config?.defaults.input.mode ?? "default"}
                onChange={(event) =>
                  updateDefaultProfile({
                    input: {
                      ...(config?.defaults.input ?? fallbackProfile.input),
                      mode: event.target.value as AppConfig["defaults"]["input"]["mode"],
                    },
                  })
                }
              >
                <option value="default">default</option>
                <option value="disabled">disabled</option>
                <option value="custom">custom</option>
              </select>
            </label>
          </div>
          <label className="check-row">
            <input
              type="checkbox"
              checked={config?.defaults.audio.enabled ?? true}
              onChange={(event) =>
                updateDefaultProfile({
                  audio: { enabled: event.target.checked },
                })
              }
            />
            <span>启用音频</span>
          </label>
          <label className="check-row">
            <input
              type="checkbox"
              checked={config?.defaults.showSystemDecorations ?? true}
              onChange={(event) =>
                updateDefaultProfile({
                  showSystemDecorations: event.target.checked,
                })
              }
            />
            <span>显示虚拟显示器系统装饰</span>
          </label>
          <label>
            <span>额外 scrcpy 参数</span>
            <input
              value={(config?.defaults.extraScrcpyArgs ?? []).join(" ")}
              onChange={(event) =>
                updateDefaultProfile({
                  extraScrcpyArgs: event.target.value.split(/\s+/).filter(Boolean),
                })
              }
              placeholder="例如 --stay-awake"
            />
          </label>
          <button onClick={saveRuntimeConfig} disabled={busy || !config}>
            保存设置并检测
          </button>
        </section>
      </aside>

      <section className="apps-pane">
        <div className="toolbar">
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索 App、包名或 Activity"
          />
          <button
            onClick={() => {
              devices
                .filter((device) => device.state === "connected")
                .forEach((device) => void scanDevice(device));
            }}
            disabled={busy || devices.length === 0}
          >
            扫描全部 App
          </button>
        </div>

        {message && <div className="message">{message}</div>}

        {apps.some((app) => app.favorite) && (
          <section className="favorites-section">
            <h2>收藏 App</h2>
            {Object.entries(favoriteAppsByDevice).map(([serial, favoriteApps]) => (
              <div key={serial} className="favorite-group">
                <span>{deviceMap[serial]?.displayName ?? serial}</span>
                <div className="favorite-list">
                  {favoriteApps.map((app) => (
                    <button
                      key={`fav-${favoriteKey(app)}`}
                      onClick={() => launch(deviceMap[serial], app)}
                      disabled={busy || !deviceMap[serial]}
                    >
                      {app.alias || app.label}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </section>
        )}

        {devices.map((device) => (
          <section key={device.serial} className="device-group">
            <div className="group-title">
              <h2>{device.displayName}</h2>
              <span>{device.serial}</span>
            </div>
            <div className="app-list">
              {(appsByDevice[device.serial] ?? []).map((app) => (
                <article
                  key={`${app.deviceSerial}|${app.packageName}|${app.activityName}`}
                  className="app-row"
                >
                  <div className="app-icon">
                    {(app.alias || app.label).slice(0, 1).toUpperCase()}
                  </div>
                  <div className="app-meta">
                    <strong>{app.alias || app.label}</strong>
                    <span>{app.packageName}</span>
                    <small>{app.activityName}</small>
                  </div>
                  <button onClick={() => editAlias(app)} disabled={busy}>
                    别名
                  </button>
                  <button onClick={() => toggleFavorite(app)} disabled={busy}>
                    {app.favorite ? "已收藏" : "收藏"}
                  </button>
                  <button onClick={() => launch(device, app)} disabled={busy}>
                    启动
                  </button>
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
          <button onClick={closeEverything} disabled={running.length === 0}>
            全部关闭
          </button>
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

        <section className="notification-panel">
          <div className="section-header">
            <h2>短信/通知</h2>
            <button onClick={clearSmsInbox} disabled={smsMessages.length === 0}>
              清空
            </button>
          </div>
          <label className="check-row">
            <input
              type="checkbox"
              checked={autoReadNotifications}
              onChange={(event) => setAutoReadNotifications(event.target.checked)}
            />
            <span>自动读取当前通知</span>
          </label>
          <div className="notification-list">
            {smsMessages.map((message) => (
              <article key={message.id} className="notification-row">
                <div>
                  <strong>{message.appLabel ?? "短信"}</strong>
                  <span>{message.deviceSerial}</span>
                  <small>{message.body}</small>
                </div>
                <button onClick={() => copySms(message.body)}>复制</button>
              </article>
            ))}
            {smsMessages.length === 0 && <p className="empty">暂无临时短信/通知</p>}
          </div>
        </section>

        <section className="layout-panel">
          <h2>布局</h2>
          <div className="layout-save-row">
            <input
              value={layoutName}
              onChange={(event) => setLayoutName(event.target.value)}
              placeholder="布局名称"
            />
            <button onClick={saveCurrentLayout} disabled={busy || running.length === 0}>
              保存
            </button>
          </div>
          <div className="layout-list">
            {(config?.layouts ?? []).map((layout) => (
              <article key={layout.id} className="layout-row">
                <div>
                  <strong>{layout.name}</strong>
                  <span>{layout.items.length} 个窗口</span>
                </div>
                <button onClick={() => restoreSavedLayout(layout)} disabled={busy}>
                  恢复
                </button>
                <button onClick={() => closeLayoutWindows(layout)} disabled={busy}>
                  关闭
                </button>
                <button onClick={() => removeLayout(layout)} disabled={busy}>
                  删除
                </button>
              </article>
            ))}
            {(config?.layouts ?? []).length === 0 && <p className="empty">还没有保存的布局</p>}
          </div>
        </section>
      </aside>
    </main>
  );
}

function StatusRow({
  label,
  ok,
  detail,
}: {
  label: string;
  ok?: boolean;
  detail?: string | null;
}) {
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
