import { useEffect } from "react";
import type { Language } from "./bindings/Language";
import type { ModelView } from "./bindings/ModelView";
import type { Snapshot } from "./bindings/Snapshot";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";
import { ModelState } from "./ModelBar";
import { ProviderHelp } from "./ProviderHelp";
import { useStrings } from "./strings";

type Props = { snapshot: Snapshot; send: Send; onClose: () => void };

export function SettingsDialog({ snapshot, send, onClose }: Props) {
  const t = useStrings();
  const { voiceModel, listenerModel, settings, providers } = snapshot;
  useEffect(() => {
    void send({ kind: "checkProviders" });
  }, [send]);
  return (
    <Dialog title={t.settings} onClose={onClose}>
      <section className="row">
        <h3>{t.language}</h3>
        <select
          aria-label={t.language}
          value={settings.language}
          onChange={(e) => send({ kind: "setLanguage", language: e.target.value as Language })}
        >
          <option value="en">English</option>
          <option value="vi">Tiếng Việt</option>
        </select>
      </section>
      <section>
        <h3>{t.voiceModel}</h3>
        <ModelRow view={voiceModel} send={send} />
      </section>
      <section>
        <h3>{t.listenerModel}</h3>
        <p className="hint">{t.listenerHint}</p>
        <ModelRow view={listenerModel} send={send} />
      </section>
      <section>
        <h3>{t.turnPause}</h3>
        <div className="row">
          <input
            type="range"
            min={0}
            max={2}
            step={0.1}
            value={settings.turnPause}
            aria-label={t.turnPause}
            onChange={(e) => send({ kind: "setTurnPause", seconds: Number(e.target.value) })}
          />
          <output>{t.seconds(settings.turnPause.toFixed(1))}</output>
        </div>
      </section>
      <section>
        <h3>{t.aiPrograms}</h3>
        <p className="hint">{t.aiProgramsHint}</p>
        <ul className="providers">
          {providers.map((view) => (
            <li key={view.provider}>
              <strong>{view.name}</strong>
              <div>
                <ProviderHelp view={view} send={send} />
              </div>
            </li>
          ))}
        </ul>
      </section>
      <div className="actions">
        <button className="primary" onClick={onClose}>
          {t.done}
        </button>
      </div>
    </Dialog>
  );
}

function ModelRow({ view, send }: { view: ModelView; send: Send }) {
  const t = useStrings();
  return (
    <div className="row">
      <ModelState view={view} send={send} />
      {view.status.kind === "ready" && (
        <button onClick={() => send({ kind: "deleteModel", model: view.model })}>{t.deleteModel}</button>
      )}
    </div>
  );
}
