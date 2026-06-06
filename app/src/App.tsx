import { useEffect, useMemo, useState } from "react";
import {
  closeAllWindows,
  closeWindow,
  getConfig,
  getRuntimeStatus,
  launchApp,
  listDevices,
  listRunningWindows,
  scanApps,
  updateConfig,
} from "./api";
import type { AppConfig, AppEntry, DeviceInfo, RunningWindow, RuntimeStatus } from "./types";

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

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [adbPath, setAdbPath] = useState("");
  const [scrcpyPath, setScrcpyPath] = useState("");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [running, setRunning] = useState<RunningWindow[]>([]);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  async function refreshAll() {
    setBusy(true);
    setMessage(null);
    try {
      const [runtimeStatus, deviceList, windows] = await Promise.all([
        getRuntimeStatus(),
        listDevices(),
        listRunningWindows(),
      ]);
      setRuntime(runtimeStatus);
      setDevices(deviceList);
      setRunning(windows);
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
          profile: app.launchDefaults ?? fallbackProfile,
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

  useEffect(() => {
    loadConfig().catch((error) => setMessage(String(error)));
    refreshAll();
  }, []);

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
              <small>{device.state}</small>
            </button>
          ))}
          {devices.length === 0 && <p className="empty">没有检测到设备</p>}
        </div>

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
          <button onClick={saveRuntimeConfig} disabled={busy || !config}>
            保存并检测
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
