import type { AppConfig, RuntimeStatus } from "../types";
import { fallbackProfile } from "../utils";

export function SettingsPanel({
  config,
  runtime,
  adbPath,
  scrcpyPath,
  busy,
  scanning,
  onAdbPathChange,
  onScrcpyPathChange,
  onUpdateDefault,
  onForceRefresh,
  onSave,
  onClose,
}: {
  config: AppConfig | null;
  runtime: RuntimeStatus | null;
  adbPath: string;
  scrcpyPath: string;
  busy: boolean;
  scanning: boolean;
  onAdbPathChange: (value: string) => void;
  onScrcpyPathChange: (value: string) => void;
  onUpdateDefault: (patch: Partial<AppConfig["defaults"]>) => void;
  onForceRefresh: () => void;
  onSave: () => void;
  onClose: () => void;
}) {
  return (
    <div className="settings-overlay">
      <section className="settings-panel">
        <div className="settings-head">
          <h2>设置</h2>
          <button className="close-btn" onClick={onClose}>×</button>
        </div>
        <div className="settings-body">

          <div className="settings-sect">
            <div className="settings-sect-title">工具路径</div>
            <label className="field">
              <span className="field-label">ADB</span>
              <span className="field-row">
                <input value={adbPath} onChange={(event) => onAdbPathChange(event.target.value)} />
                <button className="btn-ghost btn-sm" type="button">浏览</button>
              </span>
            </label>
            <label className="field">
              <span className="field-label">scrcpy</span>
              <span className="field-row">
                <input value={scrcpyPath} onChange={(event) => onScrcpyPathChange(event.target.value)} />
                <button className="btn-ghost btn-sm" type="button">浏览</button>
              </span>
            </label>
          </div>

          <div className="settings-sect">
            <div className="settings-sect-title">默认窗口</div>
            <div className="settings-row">
              <label className="sfield">
                <span className="field-label">宽度</span>
                <input type="number" value={config?.defaults.window.width ?? 540} onChange={(event) => onUpdateDefault({ window: { ...(config?.defaults.window ?? fallbackProfile.window), width: Number(event.target.value) || null } })} />
              </label>
              <label className="sfield">
                <span className="field-label">高度</span>
                <input type="number" value={config?.defaults.window.height ?? 1200} onChange={(event) => onUpdateDefault({ window: { ...(config?.defaults.window ?? fallbackProfile.window), height: Number(event.target.value) || null } })} />
              </label>
            </div>
            <label className="sfield">
              <span className="field-label">输入模式</span>
              <select value={config?.defaults.input.mode ?? "default"} onChange={(event) => onUpdateDefault({ input: { ...(config?.defaults.input ?? fallbackProfile.input), mode: event.target.value as AppConfig["defaults"]["input"]["mode"] } })}>
                <option value="default">正常操作</option>
                <option value="disabled">只看不操作</option>
                <option value="custom">自定义</option>
              </select>
            </label>
          </div>

          <div className="settings-sect">
            <div className="settings-sect-title">选项</div>
            <label className="stoggle">
              <input type="checkbox" checked={config?.defaults.audio.enabled ?? true} onChange={(event) => onUpdateDefault({ audio: { enabled: event.target.checked } })} />
              <span className="stoggle-sw" />
              <small>启用声音</small>
            </label>
            <label className="stoggle">
              <input type="checkbox" checked={config?.defaults.showSystemDecorations ?? true} onChange={(event) => onUpdateDefault({ showSystemDecorations: event.target.checked })} />
              <span className="stoggle-sw" />
              <small>显示窗口系统装饰</small>
            </label>
            <label className="sfield">
              <span className="field-label">帧率限制</span>
              <select value={config?.defaults.maxFps ?? ""} onChange={(event) => onUpdateDefault({ maxFps: event.target.value ? Number(event.target.value) : null })}>
                <option value="">无限制</option>
                <option value="30">30</option>
                <option value="24">24</option>
                <option value="15">15</option>
                <option value="10">10</option>
              </select>
            </label>
            <label className="sfield">
              <span className="field-label">视频编码器</span>
              <select value={config?.defaults.videoCodec ?? ""} onChange={(event) => onUpdateDefault({ videoCodec: event.target.value || null })}>
                <option value="">默认 (H.264)</option>
                <option value="h265">H.265 / HEVC</option>
                <option value="av1">AV1</option>
              </select>
            </label>
            <div className="settings-row">
              <label className="sfield">
                <span className="field-label">码率 (Mbit/s)</span>
                <input type="number" value={config?.defaults.videoBitRate ?? ""} placeholder="8" min="1" max="100" onChange={(event) => onUpdateDefault({ videoBitRate: event.target.value ? Number(event.target.value) : null })} />
              </label>
              <label className="sfield">
                <span className="field-label">最大编码尺寸 (px)</span>
                <input type="number" value={config?.defaults.maxSize ?? ""} placeholder="不限" min="240" max="4320" onChange={(event) => onUpdateDefault({ maxSize: event.target.value ? Number(event.target.value) : null })} />
              </label>
            </div>
            <label className="sfield">
              <span className="field-label">视频缓冲 (ms)</span>
              <input type="number" value={config?.defaults.videoBufferMs ?? ""} placeholder="0" min="0" max="500" onChange={(event) => onUpdateDefault({ videoBufferMs: event.target.value ? Number(event.target.value) : null })} />
            </label>
            <label className="sfield">
              <span className="field-label">额外 scrcpy 参数</span>
              <textarea value={(config?.defaults.extraScrcpyArgs ?? []).join(" ")} onChange={(event) => onUpdateDefault({ extraScrcpyArgs: event.target.value.split(/\s+/).filter(Boolean) })} rows={2} />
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
          <button className="btn-ghost" onClick={onForceRefresh} disabled={busy || scanning}>
            强制刷新 App
          </button>
          <button className="btn-primary" onClick={onSave} disabled={busy || !config}>
            保存设置
          </button>
        </div>
      </section>
    </div>
  );
}
