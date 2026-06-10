import type { SmsMessage } from "../types";
import { messagePreview, relativeTime, sourceName } from "../utils";

export function SmsPanel({
  messages,
  onClear,
}: {
  messages: SmsMessage[];
  onClear: () => void;
}) {
  return (
    <section className="panel">
      <div className="panel-head">
        <div className="panel-head-left">
          <h3>通知</h3>
          <span className="panel-badge">{messages.length}</span>
        </div>
        <button className="btn-ghost btn-sm" onClick={onClear} disabled={messages.length === 0}>
          清空
        </button>
      </div>
      <div className="panel-body">
        {messages.map((item) => (
          <article key={item.id} className="msg-item">
            <div className="msg-item-head">
              <strong>{sourceName(item)}</strong>
              <span>{relativeTime(item.receivedAt)}</span>
            </div>
            <p>{messagePreview(item.body)}</p>
          </article>
        ))}
        {messages.length === 0 && <p className="muted">收到通知后会显示在这里</p>}
      </div>
    </section>
  );
}
