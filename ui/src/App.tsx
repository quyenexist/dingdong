import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { exportAudio, makeSend, useApp } from "./bridge";
import { Compose } from "./Compose";
import { Listen } from "./Listen";
import { ModelBar } from "./ModelBar";
import { SettingsDialog } from "./SettingsDialog";
import { Sidebar } from "./Sidebar";
import { STRINGS, StringsContext } from "./strings";

type Mode = "compose" | "listen";
type Toast = { text: string; error: boolean; key: number };

export function App() {
  const [mode, setMode] = useState<Mode>("compose");
  const [toast, setToast] = useState<Toast | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);

  const say = useCallback((text: string, error = false) => setToast({ text, error, key: Date.now() }), []);
  const onError = useCallback((text: string) => say(text, true), [say]);
  const currentId = useRef<string | null>(null);
  const onGenerated = useCallback((id: string) => {
    if (id === currentId.current) setMode("listen");
  }, []);
  const { snapshot, playback } = useApp({ onError, onGenerated });
  const send = useMemo(() => makeSend(onError), [onError]);
  const current = snapshot?.current ?? null;

  useEffect(() => {
    currentId.current = current?.id ?? null;
    setEditing(null);
  }, [current?.id]);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), toast.error ? 6000 : 3000);
    return () => clearTimeout(timer);
  }, [toast]);

  const language = snapshot?.settings.language ?? "en";
  const t = STRINGS[language];
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  const canExport = !!current && current.duration > 0;
  const save = useCallback(async () => {
    try {
      const name = await exportAudio();
      if (name) say(t.exported(name));
    } catch (e) {
      onError(String(e));
    }
  }, [onError, say, t]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (settingsOpen || !current) return;
      if (e.metaKey && e.key === "Enter") {
        e.preventDefault();
        void send({ kind: "generate" });
      } else if (e.metaKey && e.key === "e") {
        e.preventDefault();
        if (canExport) void save();
      } else if (e.metaKey && /^[1-3]$/.test(e.key) && Number(e.key) <= current.speakers.length) {
        e.preventDefault();
        void send({ kind: "writeAs", index: Number(e.key) - 1 });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canExport, current, save, send, settingsOpen]);

  if (!snapshot) return <div className="app" aria-busy="true" />;

  return (
    <StringsContext value={t}>
    <div className="app">
      <Sidebar snapshot={snapshot} send={send} onSettings={() => setSettingsOpen(true)} />
      <main>
        {current ? (
          <>
            <header className="top">
              <input
                key={`${current.id}:${current.title}`}
                className="title"
                aria-label={t.conversationName}
                defaultValue={current.title}
                onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                onBlur={async (e) => {
                  const input = e.currentTarget;
                  if (input.value === current.title) return;
                  if (!(await send({ kind: "renameConversation", title: input.value }))) input.value = current.title;
                }}
              />
              <label className="check">
                <input
                  type="checkbox"
                  checked={snapshot.settings.showPinyin}
                  onChange={(e) => send({ kind: "setPinyin", show: e.target.checked })}
                />
                Pinyin
              </label>
              <div className="segmented" role="tablist">
                <button role="tab" aria-selected={mode === "compose"} onClick={() => setMode("compose")}>
                  {t.compose}
                </button>
                <button role="tab" aria-selected={mode === "listen"} onClick={() => setMode("listen")}>
                  {t.listen}
                </button>
              </div>
            </header>
            <ModelBar view={snapshot.voiceModel} send={send} />
            {mode === "compose" ? (
              <Compose
                key={current.id}
                snapshot={snapshot}
                conversation={current}
                playback={playback}
                editing={editing}
                setEditing={setEditing}
                send={send}
              />
            ) : (
              <Listen
                key={current.id}
                conversation={current}
                playback={playback}
                showPinyin={snapshot.settings.showPinyin}
                send={send}
                onExport={save}
                onFix={(id) => {
                  setMode("compose");
                  setEditing(id);
                }}
                onCompose={() => setMode("compose")}
              />
            )}
          </>
        ) : (
          <div className="empty">
            <p>{t.noConversation}</p>
            <button className="primary" onClick={() => send({ kind: "newConversation" })}>
              {t.newConversation}
            </button>
          </div>
        )}
      </main>
      {settingsOpen && <SettingsDialog snapshot={snapshot} send={send} onClose={() => setSettingsOpen(false)} />}
      <div className="toast-area" role="status" aria-live="polite">
        {toast && (
          <div key={toast.key} className={toast.error ? "toast error" : "toast"}>
            {toast.text}
          </div>
        )}
      </div>
    </div>
    </StringsContext>
  );
}
