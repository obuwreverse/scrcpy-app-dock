import { type RefObject } from "react";

export function StatusLog({
  logLines,
  logExpanded,
  onToggle,
  logEndRef,
}: {
  logLines: string[];
  logExpanded: boolean;
  onToggle: () => void;
  logEndRef: RefObject<HTMLDivElement>;
}) {
  return (
    <div className={`status-log ${logExpanded ? "expanded" : ""}`}>
      <button
        className="status-log-toggle"
        onClick={onToggle}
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
  );
}
