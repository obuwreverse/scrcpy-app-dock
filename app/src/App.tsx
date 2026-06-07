import { convertFileSrc } from "@tauri-apps/api/core";
import { currentMonitor } from "@tauri-apps/api/window";
import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import {
  clearSmsMessages,
  closeAllWindows,
  closeWindow,
  deleteLayout,
  getConfig,
  getRuntimeStatus,
  listDevices,
  listRunningWindows,
  listSmsMessages,
  launchApp,
  readDeviceNotifications,
  refreshAppMetadata,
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
  LaunchProfile,
  LayoutConfig,
  RunningWindow,
  RuntimeStatus,
  SmsMessage,
} from "./types";

const fallbackProfile = {
  virtualDisplay: { width: 1080, height: 2400, dpi: 420 },
  window: { width: 540, height: 1200 },
  input: { mode: "default" as const, extraArgs: [] },
  audio: { enabled: true },
  showSystemDecorations: true,
  extraScrcpyArgs: [],
};

type WorkArea = {
  x: number;
  y: number;
  width: number;
  height: number;
};

type AppContextMenu = {
  app: AppEntry;
  x: number;
  y: number;
};

function appConfigKey(app: Pick<AppEntry, "packageName" | "activityName">) {
  return `${app.packageName}/${app.activityName}`;
}

function favoriteKey(app: Pick<AppEntry, "deviceSerial" | "packageName" | "activityName">) {
  return `${app.deviceSerial}|${app.packageName}|${app.activityName}`;
}

function favoriteToKey(favorite: FavoriteAppKey) {
  return `${favorite.deviceSerial}|${favorite.packageName}|${favorite.activityName}`;
}

function groupByDevice<T extends { deviceSerial: string }>(items: T[]) {
  return items.reduce<Record<string, T[]>>((groups, item) => {
    groups[item.deviceSerial] = groups[item.deviceSerial] ?? [];
    groups[item.deviceSerial].push(item);
    return groups;
  }, {});
}

function cachedAppsFromConfig(config: AppConfig): AppEntry[] {
  const appsByDeviceAndPackage = new Map<string, AppEntry>();

  for (const [deviceSerial, deviceConfig] of Object.entries(config.devices)) {
    for (const cached of Object.values(deviceConfig.apps)) {
      const app: AppEntry = {
        deviceSerial,
        label: decodeHtmlEntities(cached.label),
        alias: cached.alias,
        packageName: cached.packageName,
        activityName: cached.activityName,
        favorite: cached.favorite,
        iconCachePath: cached.iconCachePath ?? null,
        launchDefaults: cached.lastLaunchProfile ?? config.defaults,
        lastLaunchProfile: cached.lastLaunchProfile ?? null,
      };
      const key = `${deviceSerial}|${cached.packageName}`;
      const existing = appsByDeviceAndPackage.get(key);
      if (!existing || cachedAppScore(app) > cachedAppScore(existing)) {
        appsByDeviceAndPackage.set(key, app);
      }
    }
  }

  return [...appsByDeviceAndPackage.values()];
}

function cachedAppScore(app: AppEntry) {
  let score = 0;
  if (app.iconCachePath) score += 100;
  if (app.label && app.label !== app.packageName) score += 20;
  if (!app.activityName.startsWith(".")) score += 10;
  return score;
}

function displayName(app: AppEntry) {
  return decodeHtmlEntities(app.alias || app.label || app.packageName);
}

function decodeHtmlEntities(value: string) {
  return value.replace(/&#(x?[0-9a-fA-F]+);/g, (_, entity: string) => {
    const codePoint = entity.toLowerCase().startsWith("x")
      ? Number.parseInt(entity.slice(1), 16)
      : Number.parseInt(entity, 10);
    return Number.isFinite(codePoint) ? String.fromCodePoint(codePoint) : _;
  });
}


function sourceName(message: SmsMessage) {
  const label = message.appLabel ?? "";
  if (label.includes("mms") || label.includes("sms")) return "短信";
  if (label.includes("qq")) return "QQ";
  if (label.includes("mm")) return "微信";
  return label ? label : "通知";
}

function messagePreview(body: string) {
  return body
    .replace(/\bString\s*\((.*?)\)/g, "$1")
    .replace(/\bSpannableString\s*\((.*?)\)/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

function relativeTime(value: string) {
  const delta = Date.now() - new Date(value).getTime();
  if (delta < 60_000) return "刚刚";
  if (delta < 3_600_000) return `${Math.floor(delta / 60_000)} 分钟前`;
  if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)} 小时前`;
  return new Date(value).toLocaleString();
}

function deviceStatusText(device: DeviceInfo | undefined) {
  if (!device) return "等待连接";
  const status = device.state === "connected" ? "已连接" : device.state;
  const display = device.display ? ` · ${device.display.width}x${device.display.height}` : "";
  return `${status}${display}`;
}

type DeviceDisplay = NonNullable<DeviceInfo["display"]>;
const LAUNCH_WINDOW_TOP_RESERVE = 40;

async function desktopWorkArea(): Promise<WorkArea> {
  const monitor = await currentMonitor();
  if (monitor?.workArea) {
    return {
      x: monitor.workArea.position.x,
      y: monitor.workArea.position.y,
      width: monitor.workArea.size.width,
      height: monitor.workArea.size.height,
    };
  }

  return {
    x: 0,
    y: 0,
    width: Math.max(1, window.screen.availWidth || window.innerWidth || 1),
    height: Math.max(1, window.screen.availHeight || window.innerHeight || 1),
  };
}

function fitWindowToWorkArea(
  display: DeviceDisplay,
  workArea: WorkArea,
): Required<Pick<LaunchProfile["window"], "x" | "y" | "width" | "height">> {
  const displayWidth = Math.max(1, display.width);
  const displayHeight = Math.max(1, display.height);
  const workAreaWidth = Math.max(1, workArea.width);
  const workAreaHeight = Math.max(1, workArea.height);
  const topReserve = Math.min(LAUNCH_WINDOW_TOP_RESERVE, workAreaHeight - 1);
  const availableContentHeight = Math.max(1, workAreaHeight - topReserve);
  let scale = availableContentHeight / displayHeight;
  let width = Math.round(displayWidth * scale);
  let height = availableContentHeight;

  if (width > workAreaWidth) {
    scale = workAreaWidth / displayWidth;
    width = workAreaWidth;
    height = Math.round(displayHeight * scale);
  }

  return {
    x: workArea.x + Math.max(0, Math.round((workAreaWidth - width) / 2)),
    y: workArea.y + topReserve,
    width,
    height,
  };
}

function hasCompleteWindow(profile: LaunchProfile | null | undefined): profile is LaunchProfile {
  return (
    profile?.window.x != null &&
    profile.window.y != null &&
    profile.window.width != null &&
    profile.window.height != null
  );
}

async function profileForDevice(app: AppEntry, device: DeviceInfo, fallback: AppConfig["defaults"]) {
  const savedProfile = app.lastLaunchProfile;
  const base = savedProfile ?? app.launchDefaults ?? fallback;
  if (!device.display) return base;
  const fittedWindow = hasCompleteWindow(savedProfile)
    ? savedProfile.window
    : fitWindowToWorkArea(device.display, await desktopWorkArea());

  return {
    ...base,
    virtualDisplay: {
      width: device.display.width,
      height: device.display.height,
      dpi: device.display.dpi ?? base.virtualDisplay.dpi,
    },
    window: {
      ...base.window,
      ...fittedWindow,
    },
  };
}

function hydrateAppFromConfig(app: AppEntry, config: AppConfig | null): AppEntry {
  const cached = config?.devices[app.deviceSerial]?.apps[appConfigKey(app)];
  if (!cached?.lastLaunchProfile) return app;
  return {
    ...app,
    launchDefaults: cached.lastLaunchProfile,
    lastLaunchProfile: cached.lastLaunchProfile,
  };
}

function applyRunningProfiles(apps: AppEntry[], windows: RunningWindow[]) {
  const profiles = new Map<string, LaunchProfile>();
  for (const window of windows) {
    profiles.set(
      `${window.deviceSerial}|${window.packageName}|${window.activityName}`,
      window.profile,
    );
  }

  return apps.map((app) => {
    const profile = profiles.get(favoriteKey(app));
    return profile ? { ...app, launchDefaults: profile, lastLaunchProfile: profile } : app;
  });
}

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [adbPath, setAdbPath] = useState("");
  const [scrcpyPath, setScrcpyPath] = useState("");
  const [aaptPath, setAaptPath] = useState("");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [activeDeviceSerial, setActiveDeviceSerial] = useState<string | null>(null);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [running, setRunning] = useState<RunningWindow[]>([]);
  const [smsMessages, setSmsMessages] = useState<SmsMessage[]>([]);
  const [query, setQuery] = useState("");
  const [layoutName, setLayoutName] = useState("常用布局");
  const [busy, setBusy] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [enrichState, setEnrichState] = useState<{ done: number; total: number } | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [autoReadNotifications, setAutoReadNotifications] = useState(true);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  function showToast(text: string) {
    if (toastTimer.current) clearTimeout(toastTimer.current);
    setToast(text);
    toastTimer.current = setTimeout(() => { setToast(null); toastTimer.current = null; }, 3000);
  }
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [appContextMenu, setAppContextMenu] = useState<AppContextMenu | null>(null);
  const notificationPollInFlight = useRef(false);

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
      const firstConnected = deviceList.find((device) => device.state === "connected");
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

  async function loadInitialData() {
    try {
      const nextConfig = await getConfig();
      setConfig(nextConfig);
      setAdbPath(nextConfig.runtime.adbPath);
      setScrcpyPath(nextConfig.runtime.scrcpyPath);
      setAaptPath(nextConfig.runtime.aaptPath);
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
      setApps((current) => [
        ...current.filter(
          (app) => !connected.some((device) => device.serial === app.deviceSerial),
        ),
        ...nextApps,
      ]);
      showToast(`已同步 ${nextApps.length} 个 App`);

      // Enrich apps that are still missing icons — run all in parallel
      const toEnrich = nextApps.filter((app) => !app.iconCachePath);
      if (toEnrich.length > 0) {
        setEnrichState({ done: 0, total: toEnrich.length });
        const tasks = toEnrich.map((app, index) =>
          refreshAppMetadata(app.deviceSerial, app, "store")
            .then((refreshed) => {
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
              setEnrichState((state) =>
                state ? { ...state, done: state.done + 1 } : null,
              );
            })
            .catch(() => {
              // Best-effort per-app; one failure shouldn't stop the rest
              setEnrichState((state) =>
                state ? { ...state, done: state.done + 1 } : null,
              );
            }),
        );
        await Promise.allSettled(tasks);
      }
    } finally {
      setScanning(false);
      setEnrichState(null);
    }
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
          aaptPath: aaptPath.trim(),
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
    const currentDevice = config.devices[app.deviceSerial] ?? {
      displayName: deviceMap[app.deviceSerial]?.displayName ?? app.deviceSerial,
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

  async function refreshOneApp(app: AppEntry, source: "store" | "apk") {
    setAppContextMenu(null);
    setToast(null);
    try {
      const refreshed = await refreshAppMetadata(app.deviceSerial, app, source);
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
        const deviceConfig = current.devices[app.deviceSerial];
        const key = appConfigKey(app);
        const cached = deviceConfig?.apps[key];
        if (!deviceConfig || !cached) return current;
        return {
          ...current,
          devices: {
            ...current.devices,
            [app.deviceSerial]: {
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
      showToast(`${displayName(refreshed)} 已由${source === "store" ? "应用商店" : "APK"}刷新`);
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

  useEffect(() => {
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
        const windows = await listRunningWindows();
        setRunning(windows);
        setApps((current) => applyRunningProfiles(current, windows));
      } catch {
        // Polling is best-effort; explicit refresh still reports errors.
      }
    }, 1500);
    return () => window.clearInterval(timer);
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
  const activeDevice =
    devices.find((device) => device.serial === activeDeviceSerial) ??
    devices.find((device) => device.state === "connected") ??
    devices[0];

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

  return (
    <main className="app-shell">
      <header className="dashboard-header">
        <div className="device-card">
          <button
            className="device-card-main"
            onClick={() => activeDevice && setActiveDeviceSerial(activeDevice.serial)}
          >
            <span className="phone-visual" aria-hidden="true">
              <span />
            </span>
            <span className="device-card-copy">
              <strong>{activeDevice?.displayName ?? "未连接设备"}</strong>
              <span>{deviceStatusText(activeDevice)}</span>
            </span>
            <span className="device-chevron" aria-hidden="true">›</span>
          </button>
          <div className="status-chips" aria-label="设备概览">
            <span>{connectedCount} 台在线</span>
            <span>{syncStatusText}</span>
          </div>
        </div>

        <div className="dashboard-actions">
          <button className="ghost-action" onClick={() => void handleRefresh(true)} disabled={busy || scanning}>
            同步 App
          </button>
          <button className="icon-text-button" onClick={() => setSettingsOpen(true)}>
            <span aria-hidden="true">⚙</span>
            设置
          </button>
        </div>
      </header>

      {toast && <div className="toast">{toast}</div>}

      {devices.length > 1 && (
        <section className="device-strip">
          {devices.map((device) => (
            <button
              key={device.serial}
              className={device.serial === activeDevice?.serial ? "device-pill active" : "device-pill"}
              onClick={() => setActiveDeviceSerial(device.serial)}
            >
              <strong>{device.displayName}</strong>
              <span>{deviceStatusText(device)}</span>
            </button>
          ))}
        </section>
      )}

      <section className="workspace-grid">
        <section className="launcher-pane">
          <div className="launcher-toolbar">
            <div className="launcher-heading">
              <div>
                <h1>手机 App</h1>
                <p>启动、排序和管理真实手机里的应用</p>
              </div>
              <div className="launcher-metrics">
                <span>{visibleAppCount} 个可见</span>
                <span>{running.length} 个运行</span>
              </div>
            </div>
            <label className="search-box">
              <span aria-hidden="true">⌕</span>
              <input
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="搜索手机 App"
              />
            </label>
          </div>

          <div className="app-sections">
            {favoriteApps.length > 0 && (
              <section className="app-group">
                <h2><span aria-hidden="true">★</span>收藏</h2>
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

            {regularApps.length > 0 && (
              <section className="app-group">
                <h2>全部应用</h2>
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
              </section>
            )}
            {!scanning && sortedApps.length === 0 && (
              <div className="empty-state">没有找到可启动的 App</div>
            )}
            {scanning && !enrichState && <div className="empty-state">正在同步手机 App...</div>}
            {enrichState && <div className="empty-state">正在获取图标 (同步中 {enrichState.done}/{enrichState.total})</div>}
          </div>
        </section>

        <aside className="side-stack">
          <section className="panel-section">
            <div className="panel-title">
              <h2>运行中窗口 <span>{running.length}</span></h2>
              <button onClick={closeEverything} disabled={running.length === 0}>全部关闭</button>
            </div>
            <div className="running-list">
              {Object.entries(runningByDevice).flatMap(([serial, windows]) =>
                windows.map((window) => (
                  <article key={window.id} className="running-card">
                    <AppIcon
                      app={{
                        deviceSerial: window.deviceSerial,
                        label: window.title,
                        alias: null,
                        packageName: window.packageName,
                        activityName: window.activityName,
                        favorite: false,
                        iconCachePath: apps.find((app) => app.packageName === window.packageName)?.iconCachePath ?? null,
                        launchDefaults: window.profile,
                      }}
                    />
                    <div>
                      <strong>{window.title}</strong>
                      <span>{deviceMap[serial]?.displayName ?? "手机窗口"} · USB</span>
                    </div>
                    <span className="running-dot" aria-hidden="true" />
                    <button onClick={() => void closeOne(window.id)}>关闭</button>
                  </article>
                )),
              )}
              {running.length === 0 && <p className="muted">还没有打开的窗口</p>}
            </div>
          </section>

          <section className="panel-section">
            <div className="panel-title">
              <h2>短信 / 通知</h2>
              <button onClick={clearSmsInbox} disabled={smsMessages.length === 0}>清空</button>
            </div>
            <label className="toggle-row">
              <input
                type="checkbox"
                checked={autoReadNotifications}
                onChange={(event) => setAutoReadNotifications(event.target.checked)}
              />
              <span>自动读取</span>
            </label>
            <div className="message-list">
              {smsMessages.map((item) => (
                <article key={item.id} className="message-card">
                  <div>
                    <strong>{sourceName(item)}</strong>
                    <span>{relativeTime(item.receivedAt)}</span>
                  </div>
                  <p>{messagePreview(item.body)}</p>
                </article>
              ))}
              {smsMessages.length === 0 && <p className="muted">收到短信后会显示在这里</p>}
            </div>
          </section>

          <section className="panel-section">
            <div className="panel-title">
              <h2>布局</h2>
              <button className="primary-action compact" onClick={saveCurrentLayout} disabled={running.length === 0}>保存当前布局</button>
            </div>
            <input
              value={layoutName}
              onChange={(event) => setLayoutName(event.target.value)}
              placeholder="布局名称"
            />
            <div className="layout-list">
              {(config?.layouts ?? []).map((layout) => (
                <article key={layout.id} className="layout-card">
                  <strong>{layout.name}</strong>
                  <span>{layout.items.length} 个窗口</span>
                  <button onClick={() => void restoreSavedLayout(layout)}>恢复</button>
                  <button onClick={() => void removeLayout(layout)}>删除</button>
                </article>
              ))}
            </div>
          </section>
        </aside>
      </section>

      {appContextMenu && (
        <div
          className="context-menu"
          style={{ left: appContextMenu.x, top: appContextMenu.y }}
          onClick={(event) => event.stopPropagation()}
        >
          <button onClick={() => void toggleFavorite(appContextMenu.app)}>
            <span aria-hidden="true">☆</span>
            {appContextMenu.app.favorite ? "取消收藏" : "收藏"}
          </button>
          <button onClick={() => void editAlias(appContextMenu.app)}>改名</button>
          <button onClick={() => void refreshOneApp(appContextMenu.app, "store")}>
            <span aria-hidden="true">⇧</span>
            由应用商店刷新
          </button>
          <button onClick={() => void refreshOneApp(appContextMenu.app, "apk")}>
            <span aria-hidden="true">⇪</span>
            由 APK 刷新
          </button>
          <button onClick={() => { setAppContextMenu(null); showToast(appContextMenu.app.packageName); }}>
            <span aria-hidden="true">⌘</span>
            查看包名
          </button>
        </div>
      )}

      {settingsOpen && (
        <div className="settings-overlay">
          <section className="settings-panel">
            <aside className="settings-nav" aria-label="设置分类">
              <h2>设置</h2>
              <button className="active" type="button"><span aria-hidden="true">⚙</span>常规</button>
              <button type="button"><span aria-hidden="true">▣</span>窗口</button>
              <button type="button"><span aria-hidden="true">⌨</span>输入控制</button>
              <button type="button"><span aria-hidden="true">⌘</span>快捷键</button>
              <button type="button"><span aria-hidden="true">ⓘ</span>关于</button>
            </aside>
            <div className="settings-main">
              <div className="settings-topbar">
                <h2>常规</h2>
                <button className="close-button" onClick={() => setSettingsOpen(false)}>×</button>
              </div>
              <div className="settings-content">
                <label>
                  <span>ADB 路径</span>
                  <div className="input-with-action">
                    <input value={adbPath} onChange={(event) => setAdbPath(event.target.value)} />
                    <button className="small-action" type="button">
                      浏览
                    </button>
                  </div>
                </label>
                <label>
                  <span>scrcpy 路径</span>
                  <div className="input-with-action">
                    <input value={scrcpyPath} onChange={(event) => setScrcpyPath(event.target.value)} />
                    <button className="small-action" type="button">
                      浏览
                    </button>
                  </div>
                </label>
                <label>
                  <span>aapt 路径</span>
                  <div className="input-with-action">
                    <input value={aaptPath} onChange={(event) => setAaptPath(event.target.value)} />
                    <button className="small-action" type="button">
                      浏览
                    </button>
                  </div>
                </label>
                <div className="settings-grid">
                <label>
                  <span>窗口宽度</span>
                  <input
                    type="number"
                    value={config?.defaults.window.width ?? 540}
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
                    value={config?.defaults.window.height ?? 1200}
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
                    <option value="default">正常操作</option>
                    <option value="disabled">只看不操作</option>
                    <option value="custom">自定义</option>
                  </select>
                </label>
              </div>
              <label className="toggle-row">
                <input
                  type="checkbox"
                  checked={config?.defaults.audio.enabled ?? true}
                  onChange={(event) => updateDefaultProfile({ audio: { enabled: event.target.checked } })}
                />
                <span>启用声音</span>
              </label>
              <label className="toggle-row">
                <input
                  type="checkbox"
                  checked={config?.defaults.showSystemDecorations ?? true}
                  onChange={(event) =>
                    updateDefaultProfile({ showSystemDecorations: event.target.checked })
                  }
                />
                <span>显示手机窗口系统装饰</span>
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
                />
              </label>
              <div className="runtime-status">
                <span>ADB {runtime?.adb.available ? "正常" : "不可用"}</span>
                <span>scrcpy {runtime?.scrcpy.available ? "正常" : "不可用"}</span>
                <span>aapt {aaptPath.trim() ? "已配置" : "未配置"}</span>
              </div>
            </div>
              <div className="settings-actions-row">
                <button className="ghost-action" onClick={() => void handleRefresh(true)} disabled={busy || scanning}>
                  强制刷新 App
                </button>
                <button className="primary-action" onClick={saveRuntimeConfig} disabled={busy || !config}>
                  保存设置
                </button>
              </div>
            </div>
          </section>
        </div>
      )}
    </main>
  );
}

function AppTile({
  app,
  activeDevice,
  launch,
  setDraggingKey,
  dropOnApp,
  handleAppContextMenu,
}: {
  app: AppEntry;
  activeDevice: DeviceInfo | undefined;
  launch: (device: DeviceInfo, app: AppEntry) => Promise<void>;
  setDraggingKey: (key: string | null) => void;
  dropOnApp: (app: AppEntry) => Promise<void>;
  handleAppContextMenu: (event: MouseEvent, app: AppEntry) => void;
}) {
  return (
    <article
      className={app.favorite ? "app-tile favorite" : "app-tile"}
      draggable
      onDragStart={() => setDraggingKey(appConfigKey(app))}
      onDragOver={(event) => event.preventDefault()}
      onDrop={() => void dropOnApp(app)}
      onDragEnd={() => setDraggingKey(null)}
      onContextMenu={(event) => handleAppContextMenu(event, app)}
    >
      {app.favorite && <span className="favorite-badge" aria-label="已收藏">★</span>}
      <button className="app-launch" onClick={() => activeDevice && launch(activeDevice, app)}>
        <AppIcon app={app} />
        <span className="app-label">{displayName(app)}</span>
      </button>
    </article>
  );
}

function AppIcon({ app }: { app: AppEntry }) {
  if (app.iconCachePath) {
    return (
      <span className="app-icon-wrap" aria-hidden="true">
        <span className="app-icon">
          <img src={convertFileSrc(app.iconCachePath)} alt="" />
        </span>
      </span>
    );
  }

  return (
    <span className="app-icon-wrap" aria-hidden="true">
      <span className="app-icon app-icon-fallback">{fallbackIconLetter(app)}</span>
    </span>
  );
}

function fallbackIconLetter(app: AppEntry) {
  const name = displayName(app).trim();
  if (name && !name.startsWith("com.")) return name.slice(0, 1).toUpperCase();
  const parts = app.packageName.split(".").filter(Boolean);
  const lastPart = parts.length > 0 ? parts[parts.length - 1] : "";
  return (lastPart.slice(0, 1) || name.slice(0, 1) || "?").toUpperCase();
}
