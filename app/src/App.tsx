import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import {
  clearAppMetadataCache,
  clearSmsMessages,
  closeAllWindows,
  closeWindow,
  deleteLayout,
  getBatteryInfo,
  getConfig,
  getRuntimeStatus,
  listDevices,
  listRunningWindows,
  listSmsMessages,
  launchApp,
  refreshAppMetadata,
  restoreLayout,
  saveLayout,
  scanApps,
  updateConfig,
} from "./api";
import { AppTile } from "./components/AppTile";
import { ContextMenu } from "./components/ContextMenu";
import { DeviceSwitcher } from "./components/DeviceSwitcher";
import { LayoutPanel } from "./components/LayoutPanel";
import { SettingsPanel } from "./components/SettingsPanel";
import { SmsPanel } from "./components/SmsPanel";
import { StatusLog } from "./components/StatusLog";
import { WindowPanel } from "./components/WindowPanel";
import type {
  AppConfig,
  AppEntry,
  CachedAppConfig,
  DeviceInfo,
  LayoutConfig,
  RunningWindow,
  RuntimeStatus,
  SmsMessage,
} from "./types";
import {
  appConfigKey,
  applyRunningProfiles,
  AppContextMenu,
  cachedAppsFromConfig,
  displayName,
  favoriteKey,
  favoriteToKey,
  groupByDevice,
  hydrateAppFromConfig,
  profileForDevice,
  fallbackProfile,
} from "./utils";

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [adbPath, setAdbPath] = useState("");
  const [scrcpyPath, setScrcpyPath] = useState("");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [activeDeviceSerial, setActiveDeviceSerial] = useState<string | null>(null);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [running, setRunning] = useState<RunningWindow[]>([]);
  const [smsMessages, setSmsMessages] = useState<SmsMessage[]>([]);
  const [query, setQuery] = useState("");
  const [layoutName, setLayoutName] = useState("常用布局");
  const [battery, setBattery] = useState<{ level: number; charging: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [enrichState, setEnrichState] = useState<{ done: number; total: number } | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [logLines, setLogLines] = useState<string[]>([]);
  const [logExpanded, setLogExpanded] = useState(false);
  const logEndRef = useRef<HTMLDivElement>(null);
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [appContextMenu, setAppContextMenu] = useState<AppContextMenu | null>(null);
  const [showDeviceSwitcher, setShowDeviceSwitcher] = useState(false);
  const lastLogCount = useRef(0);

  function addLog(msg: string) {
    const ts = new Date().toLocaleTimeString("zh-CN", { hour12: false });
    const line = `${ts}  ${msg}`;
    setLogLines((prev) => {
      const next = [...prev, line];
      return next.length > 80 ? next.slice(-80) : next;
    });
    setTimeout(() => logEndRef.current?.scrollIntoView({ behavior: "smooth" }), 50);
  }

  function showToast(text: string) {
    if (toastTimer.current) clearTimeout(toastTimer.current);
    setToast(text);
    addLog(text);
    toastTimer.current = setTimeout(() => { setToast(null); toastTimer.current = null; }, 3000);
  }

  async function handleRefresh(scanAppsNow = true) {
    setBusy(true);
    setToast(null);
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
      setApps((current) => applyRunningProfiles(current, windows));
      setSmsMessages(messages);
      const connectedCount = deviceList.filter((d) => d.state === "connected").length;
      addLog(`设备检测: ${connectedCount} 台在线`);
      const firstConnected = deviceList.find((device) => device.state === "connected");
      if (firstConnected) {
        try { setBattery(await getBatteryInfo(firstConnected.serial)); }
        catch { /* ignore */ }
      }
      if (!activeDeviceSerial && firstConnected) {
        setActiveDeviceSerial(firstConnected.serial);
      }
      if (scanAppsNow) {
        await scanConnectedDevices(deviceList);
      }
    } catch (error) {
      showToast(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function forceRefresh() {
    setBusy(true);
    setToast(null);
    try {
      await clearAppMetadataCache();
      if (config) {
        const canonical = activeDeviceSerial ?? "";
        const deviceConfig = config.devices[canonical];
        if (deviceConfig) {
          for (const key of Object.keys(deviceConfig.apps)) {
            deviceConfig.apps[key] = {
              ...deviceConfig.apps[key],
              iconCachePath: null,
            };
          }
        }
      }
      await handleRefresh(true);
      showToast("缓存已清空，正在重新同步");
    } catch (error) {
      showToast(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function loadInitialData() {
    try {
      const nextConfig = await getConfig();
      setConfig(nextConfig);
      setAdbPath(nextConfig.runtime.adbPath);
      setScrcpyPath(nextConfig.runtime.scrcpyPath);
      setApps(cachedAppsFromConfig(nextConfig));
      await handleRefresh(true);
    } catch (error) {
      showToast(String(error));
    }
  }

  async function scanConnectedDevices(deviceList = devices) {
    const connected = deviceList.filter((device) => device.state === "connected");
    if (connected.length === 0) return;
    setScanning(true);
    try {
      const results = await Promise.allSettled(
        connected.map((device) => scanApps(device.serial)),
      );
      const nextApps = results
        .flatMap((result) => (result.status === "fulfilled" ? result.value : []))
        .map((app) => hydrateAppFromConfig(app, config));
      const nextCanonicals = new Set(nextApps.map((a) => a.canonicalSerial));
      setApps((current) => [
        ...current.filter((app) => !nextCanonicals.has(app.canonicalSerial)),
        ...nextApps,
      ]);
      showToast(`已同步 ${nextApps.length} 个 App`);

      const toEnrich = nextApps.filter((app) => !app.iconCachePath);
      if (toEnrich.length > 0) {
        enrichAppsInBackground(toEnrich);
      }
    } finally {
      setScanning(false);
      setEnrichState(null);
    }
  }

  async function enrichAppsInBackground(apps: AppEntry[]) {
    addLog(`正在从设备获取 ${apps.length} 个应用图标...`);
    let done = 0;
    const total = apps.length;
    setEnrichState({ done, total });

    const processOne = (app: AppEntry) =>
      refreshAppMetadata(app.deviceSerial, app)
        .then((refreshed) => {
          setApps((current) =>
            current.map((item) =>
              favoriteKey(item) === favoriteKey(app)
                ? { ...item, ...refreshed, favorite: item.favorite, alias: item.alias,
                    launchDefaults: item.launchDefaults, lastLaunchProfile: item.lastLaunchProfile }
                : item,
            ),
          );
          return refreshed;
        })
        .catch((err: unknown) => {
          addLog(`${displayName(app)} 获取失败: ${String(err)}`);
          return undefined;
        })
        .finally(() => {
          done++;
          setEnrichState({ done, total });
        });

    const batchSize = 5;
    for (let i = 0; i < apps.length; i += batchSize) {
      await Promise.allSettled(
        apps.slice(i, i + batchSize).map(processOne),
      );
      addLog(`图标获取: ${Math.min(done, total)}/${total}`);
    }

    addLog(`图标获取完成: ${done}/${total}`);
    setEnrichState(null);
  }

  async function saveRuntimeConfig() {
    if (!config) return;
    setBusy(true);
    setToast(null);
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
      showToast("设置已保存");
      setSettingsOpen(false);
      await handleRefresh(false);
    } catch (error) {
      showToast(String(error));
    } finally {
      setBusy(false);
    }
  }

  function updateDefaultProfile(patch: Partial<AppConfig["defaults"]>) {
    if (!config) return;
    setConfig({
      ...config,
      defaults: {
        ...config.defaults,
        ...patch,
      },
    });
  }

  async function updateAppConfig(
    app: AppEntry,
    patch: Partial<Pick<CachedAppConfig, "alias" | "favorite">>,
    favoriteOverride?: boolean,
  ) {
    if (!config) return;

    const key = appConfigKey(app);
    const nextFavorite = favoriteOverride ?? patch.favorite ?? app.favorite;
    const currentDevice = config.devices[app.canonicalSerial] ?? {
      displayName: deviceMap[app.canonicalSerial]?.displayName ?? app.canonicalSerial,
      apps: {},
      appOrder: [],
    };
    const currentApp = currentDevice.apps[key];
    const nextCachedApp: CachedAppConfig = {
      label: app.label,
      alias: patch.alias !== undefined ? patch.alias : currentApp?.alias ?? app.alias ?? null,
      packageName: app.packageName,
      activityName: app.activityName,
      favorite: nextFavorite,
      iconCachePath: app.iconCachePath ?? currentApp?.iconCachePath ?? null,
      lastLaunchProfile: currentApp?.lastLaunchProfile ?? app.lastLaunchProfile ?? null,
    };

    const targetFavoriteKey = favoriteKey(app);
    const remainingFavorites = config.favorites.filter(
      (favorite) => favoriteToKey(favorite) !== targetFavoriteKey,
    );
    const nextFavorites = nextFavorite
      ? [
          ...remainingFavorites,
          {
            deviceSerial: app.canonicalSerial,
            packageName: app.packageName,
            activityName: app.activityName,
          },
        ]
      : remainingFavorites;

    const nextConfig = await updateConfig({
      ...config,
      devices: {
        ...config.devices,
        [app.canonicalSerial]: {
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

  async function editAlias(app: AppEntry) {
    setAppContextMenu(null);
    const nextAlias = window.prompt("给这个 App 起个名字", app.alias ?? app.label);
    if (nextAlias === null) return;
    await updateAppConfig(app, { alias: nextAlias.trim() || null });
  }

  async function toggleFavorite(app: AppEntry) {
    setAppContextMenu(null);
    await updateAppConfig(app, { favorite: !app.favorite }, !app.favorite);
  }

  async function refreshOneApp(app: AppEntry) {
    setAppContextMenu(null);
    setToast(null);
    try {
      const refreshed = await refreshAppMetadata(app.deviceSerial, app);
      setApps((current) =>
        current.map((item) =>
          favoriteKey(item) === favoriteKey(app)
            ? {
                ...item,
                ...refreshed,
                favorite: item.favorite,
                alias: item.alias,
                launchDefaults: item.launchDefaults,
                lastLaunchProfile: item.lastLaunchProfile,
              }
            : item,
        ),
      );
      setConfig((current) => {
        if (!current) return current;
        const deviceConfig = current.devices[app.canonicalSerial];
        const key = appConfigKey(app);
        const cached = deviceConfig?.apps[key];
        if (!deviceConfig || !cached) return current;
        return {
          ...current,
          devices: {
            ...current.devices,
            [app.canonicalSerial]: {
              ...deviceConfig,
              apps: {
                ...deviceConfig.apps,
                [key]: {
                  ...cached,
                  label: refreshed.label,
                  iconCachePath: refreshed.iconCachePath ?? null,
                },
              },
            },
          },
        };
      });
      showToast(`${displayName(refreshed)} 已刷新`);
    } catch (error) {
      showToast(String(error));
    }
  }

  function handleAppContextMenu(event: MouseEvent, app: AppEntry) {
    event.preventDefault();
    setAppContextMenu({
      app,
      x: Math.min(event.clientX, window.innerWidth - 170),
      y: Math.min(event.clientY, window.innerHeight - 132),
    });
  }

  async function launch(device: DeviceInfo, app: AppEntry) {
    setBusy(true);
    setToast(null);
    try {
      const window = await launchApp(
        {
          deviceSerial: app.deviceSerial,
          packageName: app.packageName,
          activityName: app.activityName,
          title: displayName(app),
          profile: await profileForDevice(app, device, config?.defaults ?? fallbackProfile),
        },
        device.displayName,
      );
      setRunning((current) => {
        const rest = current.filter((item) => item.id !== window.id);
        return [...rest, window];
      });
      addLog(`已启动: ${displayName(app)}`);
    } catch (error) {
      showToast(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function saveDeviceOrder(deviceSerial: string, orderedKeys: string[]) {
    if (!config) return;
    const currentDevice = config.devices[deviceSerial] ?? {
      displayName: deviceMap[deviceSerial]?.displayName ?? deviceSerial,
      apps: {},
      appOrder: [],
    };
    const nextConfig = await updateConfig({
      ...config,
      devices: {
        ...config.devices,
        [deviceSerial]: {
          ...currentDevice,
          appOrder: orderedKeys,
        },
      },
    });
    setConfig(nextConfig);
  }

  async function dropOnApp(target: AppEntry) {
    if (!draggingKey || !activeDevice) return;
    const visibleKeys = sortedApps.map(appConfigKey);
    const from = visibleKeys.indexOf(draggingKey);
    const to = visibleKeys.indexOf(appConfigKey(target));
    if (from < 0 || to < 0 || from === to) return;

    const next = [...visibleKeys];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    setApps((current) => {
      const currentByKey = new Map(
        current
          .filter((app) => app.deviceSerial === activeDevice.serial)
          .map((app) => [appConfigKey(app), app]),
      );
      const reordered = next
        .map((key) => currentByKey.get(key))
        .filter((app): app is AppEntry => Boolean(app));
      return [
        ...current.filter((app) => app.deviceSerial !== activeDevice.serial),
        ...reordered,
      ];
    });
    await saveDeviceOrder(activeDevice.serial, next);
  }

  async function closeOne(id: string) {
    await closeWindow(id);
    const windows = await listRunningWindows();
    setRunning(windows);
    setApps((current) => applyRunningProfiles(current, windows));
  }

  async function closeEverything() {
    await closeAllWindows();
    setRunning([]);
  }

  async function saveCurrentLayout() {
    if (!config || running.length === 0) return;
    const layout = await saveLayout(layoutName.trim() || "常用布局", running);
    setConfig({
      ...config,
      layouts: [...config.layouts, layout],
    });
    showToast(`已保存布局：${layout.name}`);
  }

  async function restoreSavedLayout(layout: LayoutConfig) {
    const windows = await restoreLayout(layout.id, devices);
    setRunning((current) => {
      const byId = new Map(current.map((window) => [window.id, window]));
      for (const window of windows) byId.set(window.id, window);
      return [...byId.values()];
    });
  }

  async function removeLayout(layout: LayoutConfig) {
    if (!config) return;
    await deleteLayout(layout.id);
    setConfig({
      ...config,
      layouts: config.layouts.filter((item) => item.id !== layout.id),
    });
  }

  async function clearSmsInbox() {
    await clearSmsMessages();
    setSmsMessages([]);
  }

  // ── Effects ─────────────────────────────────────────────────────────────

  const didInit = useRef(false);
  useEffect(() => {
    if (didInit.current) return;
    didInit.current = true;
    loadInitialData().catch((error) => showToast(String(error)));
  }, []);

  useEffect(() => {
    if (!appContextMenu) return;
    const closeMenu = () => setAppContextMenu(null);
    window.addEventListener("click", closeMenu);
    window.addEventListener("blur", closeMenu);
    return () => {
      window.removeEventListener("click", closeMenu);
      window.removeEventListener("blur", closeMenu);
    };
  }, [appContextMenu]);

  useEffect(() => {
    const timer = window.setInterval(async () => {
      try {
        const { getRecentLogs } = await import("./api");
        const lines = await getRecentLogs();
        if (lines.length > lastLogCount.current) {
          const newLines = lines.slice(lastLogCount.current);
          lastLogCount.current = lines.length;
          setLogLines((prev) => {
            const next = [...prev, ...newLines];
            return next.length > 80 ? next.slice(-80) : next;
          });
        }
      } catch { /* best-effort */ }
    }, 2000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = window.setInterval(async () => {
      try {
        const windows = await listRunningWindows();
        setRunning(windows);
        setApps((current) => applyRunningProfiles(current, windows));
      } catch {
        // Polling is best-effort; explicit refresh still reports errors.
      }
    }, 1500);
    return () => window.clearInterval(timer);
  }, []);

  // ── Derived state ────────────────────────────────────────────────────────

  const deviceMap = useMemo(
    () => Object.fromEntries(devices.map((device) => [device.serial, device])),
    [devices],
  );
  const activeDevice =
    devices.find((device) => device.serial === activeDeviceSerial) ??
    devices.find((device) => device.state === "connected") ??
    devices[0];

  useEffect(() => {
    const serial = activeDevice?.serial;
    if (!serial) return;
    const timer = window.setInterval(async () => {
      try { setBattery(await getBatteryInfo(serial)); }
      catch { /* ignore */ }
    }, 60000);
    return () => window.clearInterval(timer);
  }, [activeDevice?.serial]);

  const activeApps = useMemo(() => {
    if (!activeDevice) return [];
    const normalized = query.trim().toLowerCase();
    return apps.filter((app) => {
      if (app.deviceSerial !== activeDevice.serial) return false;
      if (!normalized) return true;
      return [displayName(app), app.packageName].join(" ").toLowerCase().includes(normalized);
    });
  }, [activeDevice, apps, query]);

  const sortedApps = useMemo(() => {
    if (!activeDevice) return [];
    const order = config?.devices[activeDevice.serial]?.appOrder ?? [];
    const orderIndex = new Map(order.map((key, index) => [key, index]));
    return [...activeApps].sort((a, b) => {
      if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
      const aIndex = orderIndex.get(appConfigKey(a)) ?? Number.MAX_SAFE_INTEGER;
      const bIndex = orderIndex.get(appConfigKey(b)) ?? Number.MAX_SAFE_INTEGER;
      if (aIndex !== bIndex) return aIndex - bIndex;
      return displayName(a).localeCompare(displayName(b), "zh-CN");
    });
  }, [activeApps, activeDevice, config]);
  const favoriteApps = sortedApps.filter((app) => app.favorite);
  const regularApps = sortedApps.filter((app) => !app.favorite);

  const runningByDevice = groupByDevice(running);
  const connectedCount = devices.filter((device) => device.state === "connected").length;
  const visibleAppCount = sortedApps.length;
  const activeAppCount = activeApps.length;
  const syncStatusText = scanning
    ? "正在同步 App"
    : enrichState
      ? `获取图标 ${enrichState.done}/${enrichState.total}`
      : `${activeAppCount} 个 App`;

  // ── Render ───────────────────────────────────────────────────────────────

  return (
    <main className="app-shell">
      {/* ── Top Bar ── */}
      <header className="top-bar">
        <button
          className="device-select"
          onClick={() => setShowDeviceSwitcher((v) => !v)}
        >
          <span className="device-select-phone" aria-hidden="true">
            <span className="device-select-phone-screen" />
          </span>
          <span className="device-select-info">
            <strong className="device-select-name">{activeDevice?.displayName ?? "未连接设备"}</strong>
            <span className={`device-select-status ${activeDevice?.state === "connected" ? "on" : "off"}`}>
              {activeDevice?.state === "connected" ? "已连接" : activeDevice?.state ?? "等待"}
            </span>
          </span>
          <span className={`device-select-chevron ${showDeviceSwitcher ? "open" : ""}`} aria-hidden="true">
            <svg width="14" height="14" viewBox="0 0 14 14" fill="none"><path d="M5 3l4 4-4 4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"/></svg>
          </span>
        </button>

        {battery && (
          <span className="battery-badge" title={`${battery.level}%${battery.charging ? " 充电中" : ""}`}>
            {battery.charging ? "⚡" : battery.level <= 20 ? "🪫" : battery.level <= 50 ? "🔋" : "🔋"}
            {battery.level}%
          </span>
        )}

        <div className="header-stats">
          {activeDevice?.display && (
            <span className="stat">{activeDevice.display.width}×{activeDevice.display.height}</span>
          )}
          <span className="stat">
            <span className={`stat-dot ${connectedCount > 0 ? "on" : ""}`} />
            {connectedCount} 台在线
          </span>
          <span className="stat stat-dim">{syncStatusText}</span>
        </div>

        <div className="header-actions">
          <button className="btn-ghost" onClick={() => void handleRefresh(true)} disabled={busy || scanning}>
            扫描设备
          </button>
          <button className="btn-ghost" onClick={() => setSettingsOpen(true)}>
            设置
          </button>
        </div>
      </header>

      {/* ── Toast ── */}
      {toast && <div className="toast">{toast}</div>}

      {/* ── Device Switcher ── */}
      {showDeviceSwitcher && (
        <DeviceSwitcher
          devices={devices}
          activeDeviceSerial={activeDeviceSerial}
          onSelect={(serial) => { setActiveDeviceSerial(serial); setShowDeviceSwitcher(false); }}
          onClose={() => setShowDeviceSwitcher(false)}
        />
      )}

      {/* ── Workspace ── */}
      <div className="workspace">
        {/* Left: App Launcher */}
        <section className="launcher">
          <div className="launcher-head">
            <label className="search-box">
              <svg className="search-icon" width="15" height="15" viewBox="0 0 15 15" fill="none">
                <circle cx="6" cy="6" r="5" stroke="currentColor" strokeWidth="1.3"/>
                <path d="M10 10l3.5 3.5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round"/>
              </svg>
              <input
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="搜索 App..."
              />
              {query && (
                <button className="search-clear" onClick={() => setQuery("")} aria-label="清除">
                  ×
                </button>
              )}
            </label>
            <div className="launcher-meta">
              <span>{visibleAppCount} 个 App</span>
              <span className="meta-sep">·</span>
              <span>{running.length} 运行中</span>
            </div>
          </div>

          <div className="app-sections">
            {favoriteApps.length > 0 && (
              <section className="app-group">
                <h2 className="section-head">
                  <svg width="14" height="14" viewBox="0 0 14 14" fill="none">
                    <path d="M7 1l1.8 3.6 4 .6-2.9 2.8.7 4L7 10.2 3.4 12l.7-4-2.9-2.8 4-.6L7 1z" fill="currentColor"/>
                  </svg>
                  收藏
                </h2>
                <div className="app-grid">
                  {favoriteApps.map((app) => (
                    <AppTile
                      key={favoriteKey(app)}
                      app={app}
                      activeDevice={activeDevice}
                      launch={launch}
                      setDraggingKey={setDraggingKey}
                      dropOnApp={dropOnApp}
                      handleAppContextMenu={handleAppContextMenu}
                    />
                  ))}
                </div>
              </section>
            )}

            <section className="app-group">
              <h2 className="section-head">全部应用</h2>
              <div className="app-grid">
                {regularApps.map((app) => (
                  <AppTile
                    key={favoriteKey(app)}
                    app={app}
                    activeDevice={activeDevice}
                    launch={launch}
                    setDraggingKey={setDraggingKey}
                    dropOnApp={dropOnApp}
                    handleAppContextMenu={handleAppContextMenu}
                  />
                ))}
              </div>
              {!scanning && sortedApps.length === 0 && (
                <div className="empty-state">没有找到可启动的 App</div>
              )}
              {scanning && !enrichState && <div className="empty-state">正在同步...</div>}
              {enrichState && <div className="empty-state">获取图标 {enrichState.done}/{enrichState.total}</div>}
            </section>
          </div>
        </section>

        {/* Right: Sidebar */}
        <aside className="sidebar">
          <WindowPanel
            running={running}
            runningByDevice={runningByDevice}
            deviceMap={deviceMap}
            apps={apps}
            onCloseOne={(id) => void closeOne(id)}
            onCloseAll={() => void closeEverything()}
          />
          <SmsPanel messages={smsMessages} onClear={() => void clearSmsInbox()} />
          <LayoutPanel
            layouts={config?.layouts ?? []}
            layoutName={layoutName}
            runningCount={running.length}
            onLayoutNameChange={setLayoutName}
            onSave={() => void saveCurrentLayout()}
            onRestore={(layout) => void restoreSavedLayout(layout)}
            onRemove={(layout) => void removeLayout(layout)}
          />
        </aside>
      </div>

      {/* ── Status Log ── */}
      <StatusLog
        logLines={logLines}
        logExpanded={logExpanded}
        onToggle={() => setLogExpanded((v) => !v)}
        logEndRef={logEndRef}
      />

      {/* ── Context Menu ── */}
      {appContextMenu && (
        <ContextMenu
          menu={appContextMenu}
          onToggleFavorite={(app) => void toggleFavorite(app)}
          onEditAlias={(app) => void editAlias(app)}
          onRefreshOne={(app) => void refreshOneApp(app)}
          onCopyPackage={(pkg) => { navigator.clipboard.writeText(pkg).then(() => showToast("已复制: " + pkg)).catch(() => showToast(pkg)); }}
          onClose={() => setAppContextMenu(null)}
        />
      )}

      {/* ── Settings ── */}
      {settingsOpen && (
        <SettingsPanel
          config={config}
          runtime={runtime}
          adbPath={adbPath}
          scrcpyPath={scrcpyPath}
          busy={busy}
          scanning={scanning}
          onAdbPathChange={setAdbPath}
          onScrcpyPathChange={setScrcpyPath}
          onUpdateDefault={updateDefaultProfile}
          onForceRefresh={() => void forceRefresh()}
          onSave={() => void saveRuntimeConfig()}
          onClose={() => setSettingsOpen(false)}
        />
      )}
    </main>
  );
}
