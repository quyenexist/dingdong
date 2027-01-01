import type { ModelView } from "./bindings/ModelView";
import type { Send } from "./bridge";
import { useStrings } from "./strings";

type Props = { view: ModelView; send: Send };

export function ModelBar({ view, send }: Props) {
  if (view.status.kind === "ready") return null;
  return (
    <div className={view.status.kind === "failed" ? "model-bar failed" : "model-bar"}>
      <ModelState view={view} send={send} />
    </div>
  );
}

export function ModelState({ view, send }: Props) {
  const t = useStrings();
  const { model, status, megabytes } = view;
  switch (status.kind) {
    case "ready":
      return <p>{t.modelReady(megabytes)}</p>;
    case "missing":
      return (
        <>
          <p>{model === "voice" ? t.voiceMissing(megabytes) : t.listenerMissing(megabytes)}</p>
          <button onClick={() => send({ kind: "downloadModel", model })}>{t.download}</button>
        </>
      );
    case "downloading":
      return (
        <>
          <p>{t.downloading(status.percent)}</p>
          <progress value={status.percent} max={100} aria-label={t.downloadProgress} />
          <button onClick={() => send({ kind: "cancelDownload", model })}>{t.stop}</button>
        </>
      );
    case "checking":
      return (
        <>
          <p>{t.checkingModel}</p>
          <progress aria-label={t.checkingModel} />
        </>
      );
    case "failed":
      return (
        <>
          <p>{status.message}</p>
          <button onClick={() => send({ kind: "downloadModel", model })}>{t.downloadAgain}</button>
        </>
      );
  }
}
