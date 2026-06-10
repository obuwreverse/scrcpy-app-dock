import { convertFileSrc } from "@tauri-apps/api/core";
import { currentMonitor } from "@tauri-apps/api/window";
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
  audio: { enabled: true, audioSource: null },
  showSystemDecorations: true,
  maxFps: null as number | null,
  videoCodec: null as string | null,
  videoBitRate: null as number | null,
  maxSize: null as number | null,
  videoBufferMs: null as number | null,
  extraScrcpyArgs: [] as string[],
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

function favoriteKey(app: Pick<AppEntry, "canonicalSerial" | "packageName" | "activityName">) {
  return `${app.canonicalSerial}|${app.packageName}|${app.activityName}`;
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
        canonicalSerial: deviceSerial,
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
  const savedProfile = app.lastLaunchProfile ?? app.launchDefaults;
  const base = savedProfile ?? fallback;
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
    maxFps: base.maxFps ?? fallback.maxFps,
    videoCodec: base.videoCodec ?? fallback.videoCodec,
    videoBitRate: fallback.videoBitRate,
    maxSize: fallback.maxSize,
    videoBufferMs: fallback.videoBufferMs,
  };
}

function hydrateAppFromConfig(app: AppEntry, config: AppConfig | null): AppEntry {
  const cached = config?.devices[app.canonicalSerial]?.apps[appConfigKey(app)];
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
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [appContextMenu, setAppContextMenu] = useState<AppContextMenu | null>(null);
  const [showDeviceSwitcher, setShowDeviceSwitcher] = useState(false);
  const lastLogCount = useRef(0);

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
      // Clear icon/name caches so everything re-fetches from scratch
      await clearAppMetadataCache();
      // Clear in-memory config caches for the current device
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

      // Enrichment runs asynchronously so the UI renders immediately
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

  // Merge backend log file lines into the ephemeral log panel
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

  const deviceMap = useMemo(
    () => Object.fromEntries(devices.map((device) => [device.serial, device])),
    [devices],
  );
  const activeDevice =
    devices.find((device) => device.serial === activeDeviceSerial) ??
    devices.find((device) => device.state === "connected") ??
    devices[0];

  // Poll battery every 60 seconds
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
        <div className="device-switcher-backdrop" onClick={() => setShowDeviceSwitcher(false)}>
          <section className="device-switcher" onClick={(e) => e.stopPropagation()}>
            <div className="device-switcher-head">
              <h2>切换设备</h2>
              <button className="close-btn" onClick={() => setShowDeviceSwitcher(false)}>×</button>
            </div>
            <div className="device-switcher-list">
              {devices.map((device) => (
                <button
                  key={device.serial}
                  className={device.serial === activeDevice?.serial ? "device-pill active" : "device-pill"}
                  onClick={() => { setActiveDeviceSerial(device.serial); setShowDeviceSwitcher(false); }}
                >
                  <span className="device-pill-name">{device.displayName}</span>
                  <span className="device-pill-meta">{device.model ?? device.serial}</span>
                  <span className={`device-pill-status ${device.state === "connected" ? "on" : ""}`}>
                    {device.state === "connected" ? "已连接" : device.state}
                  </span>
                </button>
              ))}
              {devices.length === 0 && <p className="muted">没有检测到设备</p>}
            </div>
          </section>
        </div>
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
          {/* Running Windows */}
          <section className="panel">
            <div className="panel-head">
              <div className="panel-head-left">
                <h3>运行中</h3>
                <span className="panel-badge">{running.length}</span>
              </div>
              <button className="btn-ghost btn-sm" onClick={closeEverything} disabled={running.length === 0}>
                全部关闭
              </button>
            </div>
            <div className="panel-body">
              {Object.entries(runningByDevice).flatMap(([serial, windows]) =>
                windows.map((window) => (
                  <article key={window.id} className="running-item">
                    <AppIcon
                      app={{
                        deviceSerial: window.deviceSerial,
                        canonicalSerial: window.deviceSerial,
                        label: window.title,
                        alias: null,
                        packageName: window.packageName,
                        activityName: window.activityName,
                        favorite: false,
                        iconCachePath: apps.find((app) => app.packageName === window.packageName)?.iconCachePath ?? null,
                        launchDefaults: window.profile,
                      }}
                    />
                    <span className="running-item-info">
                      <span className="running-item-name">{window.title}</span>
                      <span className="running-item-meta">{deviceMap[serial]?.displayName ?? "窗口"}</span>
                    </span>
                    <span className="running-dot" />
                    <button className="close-btn" onClick={() => void closeOne(window.id)}>×</button>
                  </article>
                )),
              )}
              {running.length === 0 && <p className="muted">还没有打开的窗口</p>}
            </div>
          </section>

          {/* SMS / Notifications */}
          <section className="panel">
            <div className="panel-head">
              <div className="panel-head-left">
                <h3>通知</h3>
                <span className="panel-badge">{smsMessages.length}</span>
              </div>
              <button className="btn-ghost btn-sm" onClick={clearSmsInbox} disabled={smsMessages.length === 0}>
                清空
              </button>
            </div>
            <div className="panel-body">
              {smsMessages.map((item) => (
                <article key={item.id} className="msg-item">
                  <div className="msg-item-head">
                    <strong>{sourceName(item)}</strong>
                    <span>{relativeTime(item.receivedAt)}</span>
                  </div>
                  <p>{messagePreview(item.body)}</p>
                </article>
              ))}
              {smsMessages.length === 0 && <p className="muted">收到通知后会显示在这里</p>}
            </div>
          </section>

          {/* Layouts */}
          <section className="panel">
            <div className="panel-head">
              <h3>布局</h3>
              <div className="panel-head-spacer" />
              <button className="btn-ghost btn-sm" onClick={saveCurrentLayout} disabled={running.length === 0}>
                保存当前
              </button>
            </div>
            <div className="panel-body">
              <input
                className="panel-input"
                value={layoutName}
                onChange={(event) => setLayoutName(event.target.value)}
                placeholder="布局名称"
              />
              {(config?.layouts ?? []).map((layout) => (
                <article key={layout.id} className="layout-item">
                  <span className="layout-item-name">{layout.name}</span>
                  <span className="layout-item-count">{layout.items.length}</span>
                  <button className="btn-ghost btn-sm" onClick={() => void restoreSavedLayout(layout)}>恢复</button>
                  <button className="btn-ghost btn-sm" onClick={() => void removeLayout(layout)}>删除</button>
                </article>
              ))}
              {(config?.layouts ?? []).length === 0 && <p className="muted">保存窗口布局以便快速恢复</p>}
            </div>
          </section>
        </aside>
      </div>

      {/* ── Status Log ── */}
      <div className={`status-log ${logExpanded ? "expanded" : ""}`}>
        <button
          className="status-log-toggle"
          onClick={() => setLogExpanded((v) => !v)}
          title={logExpanded ? "收起日志" : "展开日志"}
        >
          <span className="status-log-arrow">{logExpanded ? "▼" : "▲"}</span>
          <span className="status-log-latest">
            {logLines.length > 0 ? logLines[logLines.length - 1] : "就绪"}
          </span>
        </button>
        {logExpanded && (
          <div className="status-log-body">
            {logLines.length === 0 && <div className="status-log-empty">暂无日志</div>}
            {logLines.map((line, i) => (
              <div key={i} className="status-log-line">{line}</div>
            ))}
            <div ref={logEndRef} />
          </div>
        )}
      </div>

      {/* ── Context Menu ── */}
      {appContextMenu && (
        <div
          className="context-menu"
          style={{ left: appContextMenu.x, top: appContextMenu.y }}
          onClick={(event) => event.stopPropagation()}
        >
          <button onClick={() => void toggleFavorite(appContextMenu.app)}>
            {appContextMenu.app.favorite ? "☆ 取消收藏" : "★ 收藏"}
          </button>
          <button onClick={() => void editAlias(appContextMenu.app)}>✎ 改名</button>
          <hr />
          <button onClick={() => void refreshOneApp(appContextMenu.app)}>
            刷新图标
          </button>
          <hr />
          <button onClick={() => { const pkg = appContextMenu.app.packageName; setAppContextMenu(null); navigator.clipboard.writeText(pkg).then(() => showToast("已复制: " + pkg)).catch(() => showToast(pkg)); }}>
            查看包名
          </button>
        </div>
      )}

      {/* ── Settings ── */}
      {settingsOpen && (
        <div className="settings-overlay">
          <section className="settings-panel">
            <div className="settings-head">
              <h2>设置</h2>
              <button className="close-btn" onClick={() => setSettingsOpen(false)}>×</button>
            </div>
            <div className="settings-body">

              <div className="settings-sect">
                <div className="settings-sect-title">工具路径</div>
                <label className="field">
                  <span className="field-label">ADB</span>
                  <span className="field-row">
                    <input value={adbPath} onChange={(event) => setAdbPath(event.target.value)} />
                    <button className="btn-ghost btn-sm" type="button">浏览</button>
                  </span>
                </label>
                <label className="field">
                  <span className="field-label">scrcpy</span>
                  <span className="field-row">
                    <input value={scrcpyPath} onChange={(event) => setScrcpyPath(event.target.value)} />
                    <button className="btn-ghost btn-sm" type="button">浏览</button>
                  </span>
                </label>

              </div>

              <div className="settings-sect">
                <div className="settings-sect-title">默认窗口</div>
                <div className="settings-row">
                  <label className="sfield">
                    <span className="field-label">宽度</span>
                    <input type="number" value={config?.defaults.window.width ?? 540} onChange={(event) => updateDefaultProfile({ window: { ...(config?.defaults.window ?? fallbackProfile.window), width: Number(event.target.value) || null } })} />
                  </label>
                  <label className="sfield">
                    <span className="field-label">高度</span>
                    <input type="number" value={config?.defaults.window.height ?? 1200} onChange={(event) => updateDefaultProfile({ window: { ...(config?.defaults.window ?? fallbackProfile.window), height: Number(event.target.value) || null } })} />
                  </label>
                </div>
                <label className="sfield">
                  <span className="field-label">输入模式</span>
                  <select value={config?.defaults.input.mode ?? "default"} onChange={(event) => updateDefaultProfile({ input: { ...(config?.defaults.input ?? fallbackProfile.input), mode: event.target.value as AppConfig["defaults"]["input"]["mode"] } })}>
                    <option value="default">正常操作</option>
                    <option value="disabled">只看不操作</option>
                    <option value="custom">自定义</option>
                  </select>
                </label>
              </div>

              <div className="settings-sect">
                <div className="settings-sect-title">选项</div>
                <label className="stoggle">
                  <input type="checkbox" checked={config?.defaults.audio.enabled ?? true} onChange={(event) => updateDefaultProfile({ audio: { enabled: event.target.checked } })} />
                  <span className="stoggle-sw" />
                  <small>启用声音</small>
                </label>
                <label className="stoggle">
                  <input type="checkbox" checked={config?.defaults.showSystemDecorations ?? true} onChange={(event) => updateDefaultProfile({ showSystemDecorations: event.target.checked })} />
                  <span className="stoggle-sw" />
                  <small>显示窗口系统装饰</small>
                </label>
                <label className="sfield">
                  <span className="field-label">帧率限制</span>
                  <select value={config?.defaults.maxFps ?? ""} onChange={(event) => updateDefaultProfile({ maxFps: event.target.value ? Number(event.target.value) : null })}>
                    <option value="">无限制</option>
                    <option value="30">30</option>
                    <option value="24">24</option>
                    <option value="15">15</option>
                    <option value="10">10</option>
                  </select>
                </label>
                <label className="sfield">
                  <span className="field-label">视频编码器</span>
                  <select value={config?.defaults.videoCodec ?? ""} onChange={(event) => updateDefaultProfile({ videoCodec: event.target.value || null })}>
                    <option value="">默认 (H.264)</option>
                    <option value="h265">H.265 / HEVC</option>
                    <option value="av1">AV1</option>
                  </select>
                </label>
                <div className="settings-row">
                  <label className="sfield">
                    <span className="field-label">码率 (Mbit/s)</span>
                    <input type="number" value={config?.defaults.videoBitRate ?? ""} placeholder="8" min="1" max="100" onChange={(event) => updateDefaultProfile({ videoBitRate: event.target.value ? Number(event.target.value) : null })} />
                  </label>
                  <label className="sfield">
                    <span className="field-label">最大编码尺寸 (px)</span>
                    <input type="number" value={config?.defaults.maxSize ?? ""} placeholder="不限" min="240" max="4320" onChange={(event) => updateDefaultProfile({ maxSize: event.target.value ? Number(event.target.value) : null })} />
                  </label>
                </div>
                <label className="sfield">
                  <span className="field-label">视频缓冲 (ms)</span>
                  <input type="number" value={config?.defaults.videoBufferMs ?? ""} placeholder="0" min="0" max="500" onChange={(event) => updateDefaultProfile({ videoBufferMs: event.target.value ? Number(event.target.value) : null })} />
                </label>
                <label className="sfield">
                  <span className="field-label">额外 scrcpy 参数</span>
                  <textarea value={(config?.defaults.extraScrcpyArgs ?? []).join(" ")} onChange={(event) => updateDefaultProfile({ extraScrcpyArgs: event.target.value.split(/\s+/).filter(Boolean) })} rows={2} />
                </label>
              </div>

              <div className="settings-sect">
                <div className="runtime-badges">
                  <span className={`rbadge ${runtime?.adb.available ? "ok" : ""}`}>ADB {runtime?.adb.available ? "OK" : "NO"}</span>
                  <span className={`rbadge ${runtime?.scrcpy.available ? "ok" : ""}`}>scrcpy {runtime?.scrcpy.available ? "OK" : "NO"}</span>
                </div>
              </div>

            </div>
            <div className="settings-foot">
              <button className="btn-ghost" onClick={() => void forceRefresh()} disabled={busy || scanning}>
                强制刷新 App
              </button>
              <button className="btn-primary" onClick={saveRuntimeConfig} disabled={busy || !config}>
                保存设置
              </button>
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
