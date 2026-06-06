import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppEntry,
  DeviceInfo,
  LaunchRequest,
  RunningWindow,
  RuntimeStatus,
} from "./types";

export function getConfig() {
  return invoke<AppConfig>("get_config");
}

export function updateConfig(config: AppConfig) {
  return invoke<AppConfig>("update_config", { config });
}

export function getRuntimeStatus() {
  return invoke<RuntimeStatus>("get_runtime_status");
}

export function listDevices() {
  return invoke<DeviceInfo[]>("list_devices");
}

export function scanApps(deviceSerial: string) {
  return invoke<AppEntry[]>("scan_apps", { deviceSerial });
}

export function launchApp(request: LaunchRequest, deviceDisplayName: string) {
  return invoke<RunningWindow>("launch_app", { request, deviceDisplayName });
}

export function listRunningWindows() {
  return invoke<RunningWindow[]>("list_running_windows");
}

export function closeWindow(id: string) {
  return invoke<void>("close_window", { id });
}

export function closeAllWindows() {
  return invoke<void>("close_all_windows");
}
