import { useState } from "react";
import type { Snapshot } from "./bindings/Snapshot";
import type { Summary } from "./bindings/Summary";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";

type Props = { snapshot: Snapshot; send: Send; onSettings: () => void };

export function Sidebar({ snapshot, send, onSettings }: Props) {
  const [deleting, setDeleting] = useState<Summary | null>(null);
  return (
    <nav className="sidebar" aria-label="Hội thoại">
      <h1>DingDong</h1>
      <ul>
        {snapshot.conversations.map((c) => (
          <li key={c.id} className={c.id === snapshot.current?.id ? "selected" : undefined}>
            <button
              className="open"
              title={c.title}
              aria-current={c.id === snapshot.current?.id}
              onClick={() => send({ kind: "openConversation", id: c.id })}
            >
              <span className="avatar" aria-hidden="true">
                {[...c.title][0]}
              </span>
              <span className="name">{c.title}</span>
            </button>
            <button className="icon delete" aria-label={`Xóa ${c.title}`} onClick={() => setDeleting(c)}>
              ✕
            </button>
          </li>
        ))}
      </ul>
      <button className="side-action" title="Hội thoại mới" onClick={() => send({ kind: "newConversation" })}>
        <span aria-hidden="true">＋</span>
        <span className="name">Hội thoại mới</span>
      </button>
      <button className="side-action" title="Cài đặt" onClick={onSettings}>
        <span aria-hidden="true">⚙︎</span>
        <span className="name">Cài đặt</span>
      </button>
      {deleting && (
        <Dialog title="Xóa hội thoại?" onClose={() => setDeleting(null)}>
          <p>“{deleting.title}” và âm thanh của hội thoại này sẽ bị xóa hẳn.</p>
          <div className="actions">
            <button onClick={() => setDeleting(null)}>Giữ lại</button>
            <button
              className="danger"
              onClick={() => {
                void send({ kind: "deleteConversation", id: deleting.id });
                setDeleting(null);
              }}
            >
              Xóa
            </button>
          </div>
        </Dialog>
      )}
    </nav>
  );
}
