import type { AppEntry, RunningWindow } from "../types";
import { AppIcon } from "./AppIcon";

export function WindowPanel({
  running,
  runningByDevice,
  deviceMap,
  apps,
  onCloseOne,
  onCloseAll,
}: {
  running: RunningWindow[];
  runningByDevice: Record<string, RunningWindow[]>;
  deviceMap: Record<string, { displayName?: string }>;
  apps: AppEntry[];
  onCloseOne: (id: string) => void;
  onCloseAll: () => void;
}) {
  return (
    <section className="panel">
      <div className="panel-head">
        <div className="panel-head-left">
          <h3>运行中</h3>
          <span className="panel-badge">{running.length}</span>
        </div>
        <button className="btn-ghost btn-sm" onClick={onCloseAll} disabled={running.length === 0}>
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
              <button className="close-btn" onClick={() => onCloseOne(window.id)}>×</button>
            </article>
          )),
        )}
        {running.length === 0 && <p className="muted">还没有打开的窗口</p>}
      </div>
    </section>
  );
}
