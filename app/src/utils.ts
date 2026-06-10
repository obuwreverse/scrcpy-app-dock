import { currentMonitor } from "@tauri-apps/api/window";
import type { AppConfig, AppEntry, DeviceInfo, FavoriteAppKey, LaunchProfile, RunningWindow, SmsMessage } from "./types";

// ── Types ───────────────────────────────────────────────────────────────────

export type WorkArea = { x: number; y: number; width: number; height: number };

export type AppContextMenu = { app: AppEntry; x: number; y: number };

export type DeviceDisplay = NonNullable<DeviceInfo["display"]>;

export const LAUNCH_WINDOW_TOP_RESERVE = 40;

// ── Fallback profile ────────────────────────────────────────────────────────

export const fallbackProfile = {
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

// ── Key helpers ─────────────────────────────────────────────────────────────

export function appConfigKey(app: Pick<AppEntry, "packageName" | "activityName">) {
  return `${app.packageName}/${app.activityName}`;
}

export function favoriteKey(app: Pick<AppEntry, "canonicalSerial" | "packageName" | "activityName">) {
  return `${app.canonicalSerial}|${app.packageName}|${app.activityName}`;
}

export function favoriteToKey(favorite: FavoriteAppKey) {
  return `${favorite.deviceSerial}|${favorite.packageName}|${favorite.activityName}`;
}

export function groupByDevice<T extends { deviceSerial: string }>(items: T[]) {
  return items.reduce<Record<string, T[]>>((groups, item) => {
    groups[item.deviceSerial] = groups[item.deviceSerial] ?? [];
    groups[item.deviceSerial].push(item);
    return groups;
  }, {});
}

// ── Display helpers ─────────────────────────────────────────────────────────

export function displayName(app: AppEntry) {
  return decodeHtmlEntities(app.alias || app.label || app.packageName);
}

export function decodeHtmlEntities(value: string) {
  return value.replace(/&#(x?[0-9a-fA-F]+);/g, (_, entity: string) => {
    const codePoint = entity.toLowerCase().startsWith("x")
      ? Number.parseInt(entity.slice(1), 16)
      : Number.parseInt(entity, 10);
    return Number.isFinite(codePoint) ? String.fromCodePoint(codePoint) : _;
  });
}

export function fallbackIconLetter(app: AppEntry) {
  const name = displayName(app).trim();
  if (name && !name.startsWith("com.")) return name.slice(0, 1).toUpperCase();
  const parts = app.packageName.split(".").filter(Boolean);
  const lastPart = parts.length > 0 ? parts[parts.length - 1] : "";
  return (lastPart.slice(0, 1) || name.slice(0, 1) || "?").toUpperCase();
}

// ── SMS helpers ─────────────────────────────────────────────────────────────

export function sourceName(message: SmsMessage) {
  const label = message.appLabel ?? "";
  if (label.includes("mms") || label.includes("sms")) return "短信";
  if (label.includes("qq")) return "QQ";
  if (label.includes("mm")) return "微信";
  return label ? label : "通知";
}

export function messagePreview(body: string) {
  return body
    .replace(/\bString\s*\((.*?)\)/g, "$1")
    .replace(/\bSpannableString\s*\((.*?)\)/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

export function relativeTime(value: string) {
  const delta = Date.now() - new Date(value).getTime();
  if (delta < 60_000) return "刚刚";
  if (delta < 3_600_000) return `${Math.floor(delta / 60_000)} 分钟前`;
  if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)} 小时前`;
  return new Date(value).toLocaleString();
}

export function deviceStatusText(device: DeviceInfo | undefined) {
  if (!device) return "等待连接";
  const status = device.state === "connected" ? "已连接" : device.state;
  const display = device.display ? ` · ${device.display.width}x${device.display.height}` : "";
  return `${status}${display}`;
}

// ── Cached apps from config ─────────────────────────────────────────────────

export function cachedAppsFromConfig(config: AppConfig): AppEntry[] {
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

// ── Window layout helpers ───────────────────────────────────────────────────

export async function desktopWorkArea(): Promise<WorkArea> {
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

export function fitWindowToWorkArea(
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

export function hasCompleteWindow(profile: LaunchProfile | null | undefined): profile is LaunchProfile {
  return (
    profile?.window.x != null &&
    profile.window.y != null &&
    profile.window.width != null &&
    profile.window.height != null
  );
}

export async function profileForDevice(app: AppEntry, device: DeviceInfo, fallback: AppConfig["defaults"]) {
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

export function hydrateAppFromConfig(app: AppEntry, config: AppConfig | null): AppEntry {
  const cached = config?.devices[app.canonicalSerial]?.apps[appConfigKey(app)];
  if (!cached?.lastLaunchProfile) return app;
  return {
    ...app,
    launchDefaults: cached.lastLaunchProfile,
    lastLaunchProfile: cached.lastLaunchProfile,
  };
}

export function applyRunningProfiles(apps: AppEntry[], windows: RunningWindow[]) {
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
