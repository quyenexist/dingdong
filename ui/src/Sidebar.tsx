import { useState } from "react";
import type { Snapshot } from "./bindings/Snapshot";
import type { Summary } from "./bindings/Summary";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";
import { PlusIcon, SettingsIcon } from "./Icons";
import { useStrings } from "./strings";

type Props = { snapshot: Snapshot; send: Send; onSettings: () => void };

export function Sidebar({ snapshot, send, onSettings }: Props) {
  const t = useStrings();
  const [deleting, setDeleting] = useState<Summary | null>(null);
  return (
    <nav className="sidebar" aria-label={t.conversations}>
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
            <button className="icon delete" aria-label={t.deleteNamed(c.title)} onClick={() => setDeleting(c)}>
              ✕
            </button>
          </li>
        ))}
      </ul>
      <button className="side-action" title={t.newConversation} onClick={() => send({ kind: "newConversation" })}>
        <PlusIcon />
        <span className="name">{t.newConversation}</span>
      </button>
      <button className="side-action" title={t.settings} onClick={onSettings}>
        <SettingsIcon />
        <span className="name">{t.settings}</span>
      </button>
      {deleting && (
        <Dialog title={t.deleteTitle} onClose={() => setDeleting(null)}>
          <p>{t.deleteBody(deleting.title)}</p>
          <div className="actions">
            <button onClick={() => setDeleting(null)}>{t.keep}</button>
            <button
              className="danger"
              onClick={() => {
                void send({ kind: "deleteConversation", id: deleting.id });
                setDeleting(null);
              }}
            >
              {t.delete}
            </button>
          </div>
        </Dialog>
      )}
    </nav>
  );
}
