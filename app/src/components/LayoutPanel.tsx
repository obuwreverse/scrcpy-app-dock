import type { LayoutConfig } from "../types";

export function LayoutPanel({
  layouts,
  layoutName,
  runningCount,
  onLayoutNameChange,
  onSave,
  onRestore,
  onRemove,
}: {
  layouts: LayoutConfig[];
  layoutName: string;
  runningCount: number;
  onLayoutNameChange: (name: string) => void;
  onSave: () => void;
  onRestore: (layout: LayoutConfig) => void;
  onRemove: (layout: LayoutConfig) => void;
}) {
  return (
    <section className="panel">
      <div className="panel-head">
        <h3>布局</h3>
        <div className="panel-head-spacer" />
        <button className="btn-ghost btn-sm" onClick={onSave} disabled={runningCount === 0}>
          保存当前
        </button>
      </div>
      <div className="panel-body">
        <input
          className="panel-input"
          value={layoutName}
          onChange={(event) => onLayoutNameChange(event.target.value)}
          placeholder="布局名称"
        />
        {layouts.map((layout) => (
          <article key={layout.id} className="layout-item">
            <span className="layout-item-name">{layout.name}</span>
            <span className="layout-item-count">{layout.items.length}</span>
            <button className="btn-ghost btn-sm" onClick={() => onRestore(layout)}>恢复</button>
            <button className="btn-ghost btn-sm" onClick={() => onRemove(layout)}>删除</button>
          </article>
        ))}
        {layouts.length === 0 && <p className="muted">保存窗口布局以便快速恢复</p>}
      </div>
    </section>
  );
}
