export type RuntimeCheck = {
  path: string;
  available: boolean;
  version?: string | null;
  message?: string | null;
};

export type RuntimeStatus = {
  adb: RuntimeCheck;
  scrcpy: RuntimeCheck;
};

export type DeviceInfo = {
  serial: string;
  displayName: string;
  model?: string | null;
  manufacturer?: string | null;
  display?: {
    width: number;
    height: number;
    dpi?: number | null;
  } | null;
  state: "connected" | "offline" | "unauthorized";
  isDefault: boolean;
};

export type LaunchProfile = {
  virtualDisplay: {
    width: number;
    height: number;
    dpi?: number | null;
  };
  window: {
    x?: number | null;
    y?: number | null;
    width?: number | null;
    height?: number | null;
  };
  input: {
    mode: "default" | "disabled" | "custom";
    extraArgs: string[];
  };
  audio: {
    enabled: boolean;
    audioSource?: string | null;
  };
  showSystemDecorations: boolean;
  maxFps?: number | null;
  videoCodec?: string | null;
  videoBitRate?: number | null;
  maxSize?: number | null;
  videoBufferMs?: number | null;
  extraScrcpyArgs: string[];
};

export type AppEntry = {
  deviceSerial: string;
  canonicalSerial: string;
  label: string;
  alias?: string | null;
  packageName: string;
  activityName: string;
  favorite: boolean;
  iconCachePath?: string | null;
  launchDefaults: LaunchProfile;
  lastLaunchProfile?: LaunchProfile | null;
};

export type LaunchRequest = {
  deviceSerial: string;
  packageName: string;
  activityName: string;
  title: string;
  profile: LaunchProfile;
};

export type RunningWindow = {
  id: string;
  deviceSerial: string;
  deviceDisplayName: string;
  packageName: string;
  activityName: string;
  title: string;
  pid: number;
  startedAt: string;
  profile: LaunchProfile;
  state: "starting" | "running" | "exited" | "failed";
};

export type FavoriteAppKey = {
  deviceSerial: string;
  packageName: string;
  activityName: string;
};

export type CachedAppConfig = {
  label: string;
  alias?: string | null;
  packageName: string;
  activityName: string;
  favorite: boolean;
  iconCachePath?: string | null;
  lastLaunchProfile?: LaunchProfile | null;
};

export type DeviceConfig = {
  displayName: string;
  apps: Record<string, CachedAppConfig>;
  appOrder: string[];
};

export type LayoutItemConfig = {
  deviceSerial: string;
  packageName: string;
  activityName: string;
  title: string;
  profile: LaunchProfile;
};

export type LayoutConfig = {
  id: string;
  name: string;
  items: LayoutItemConfig[];
};

export type SmsMessage = {
  id: string;
  deviceSerial: string;
  appLabel?: string | null;
  body: string;
  receivedAt: string;
};

export type AppConfig = {
  runtime: {
    adbPath: string;
    scrcpyPath: string;
  };
  defaultDeviceSerial?: string | null;
  devices: Record<string, DeviceConfig>;
  favorites: FavoriteAppKey[];
  layouts: LayoutConfig[];
  defaults: LaunchProfile;
};
