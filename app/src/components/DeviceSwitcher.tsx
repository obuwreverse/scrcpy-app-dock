import type { DeviceInfo } from "../types";

export function DeviceSwitcher({
  devices,
  activeDeviceSerial,
  onSelect,
  onClose,
}: {
  devices: DeviceInfo[];
  activeDeviceSerial: string | null;
  onSelect: (serial: string) => void;
  onClose: () => void;
}) {
  return (
    <div className="device-switcher-backdrop" onClick={onClose}>
      <section className="device-switcher" onClick={(e) => e.stopPropagation()}>
        <div className="device-switcher-head">
          <h2>切换设备</h2>
          <button className="close-btn" onClick={onClose}>×</button>
        </div>
        <div className="device-switcher-list">
          {devices.map((device) => (
            <button
              key={device.serial}
              className={device.serial === activeDeviceSerial ? "device-pill active" : "device-pill"}
              onClick={() => onSelect(device.serial)}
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
  );
}
