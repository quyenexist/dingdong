import type { Snapshot } from "./bindings/Snapshot";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";
import { ModelState } from "./ModelBar";

type Props = { snapshot: Snapshot; send: Send; onClose: () => void };

export function SettingsDialog({ snapshot, send, onClose }: Props) {
  const { model, modelMegabytes, settings } = snapshot;
  return (
    <Dialog title="Cài đặt" onClose={onClose}>
      <section>
        <h3>Model giọng</h3>
        <div className="row">
          <ModelState model={model} megabytes={modelMegabytes} send={send} />
          {model.kind === "ready" && <button onClick={() => send({ kind: "deleteModel" })}>Xóa model</button>}
        </div>
      </section>
      <section>
        <h3>Nghỉ giữa hai lượt nói</h3>
        <div className="row">
          <input
            type="range"
            min={0}
            max={2}
            step={0.1}
            value={settings.turnPause}
            aria-label="Nghỉ giữa hai lượt nói"
            onChange={(e) => send({ kind: "setTurnPause", seconds: Number(e.target.value) })}
          />
          <output>{settings.turnPause.toFixed(1)} giây</output>
        </div>
      </section>
      <div className="actions">
        <button className="primary" onClick={onClose}>
          Xong
        </button>
      </div>
    </Dialog>
  );
}
