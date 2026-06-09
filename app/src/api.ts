import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppEntry,
  DeviceInfo,
  LayoutConfig,
  LaunchRequest,
  RunningWindow,
  RuntimeStatus,
  SmsMessage,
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

export function refreshAppMetadata(deviceSerial: string, app: AppEntry) {
  return invoke<AppEntry>("refresh_app_metadata", { deviceSerial, app });
}

export function clearAppMetadataCache() {
  return invoke<void>("clear_app_metadata_cache");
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

export function saveLayout(name: string, windows: RunningWindow[]) {
  return invoke<LayoutConfig>("save_layout", { name, windows });
}

export function deleteLayout(id: string) {
  return invoke<void>("delete_layout", { id });
}

export function restoreLayout(id: string, devices: DeviceInfo[]) {
  return invoke<RunningWindow[]>("restore_layout", { id, devices });
}

export function listSmsMessages() {
  return invoke<SmsMessage[]>("list_sms_messages");
}

export function clearSmsMessages() {
  return invoke<void>("clear_sms_messages");
}

export function getRecentLogs() {
  return invoke<string[]>("get_recent_logs");
}

export function logMessage(message: string) {
  return invoke<void>("log_message", { message });
}

export function getDeviceVolume(deviceSerial: string) {
  return invoke<number>("get_device_volume", { deviceSerial });
}

export function setDeviceVolume(deviceSerial: string, volume: number) {
  return invoke<void>("set_device_volume", { deviceSerial, volume });
}

export function readDeviceNotifications(deviceSerial: string) {
  return invoke<SmsMessage[]>("read_device_notifications", { deviceSerial });
}
