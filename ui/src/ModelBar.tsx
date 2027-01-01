import type { ModelStatus } from "./bindings/ModelStatus";
import type { Send } from "./bridge";

type Props = { model: ModelStatus; megabytes: number; send: Send };

export function ModelBar({ model, megabytes, send }: Props) {
  if (model.kind === "ready") return null;
  return (
    <div className={model.kind === "failed" ? "model-bar failed" : "model-bar"}>
      <ModelState model={model} megabytes={megabytes} send={send} />
    </div>
  );
}

export function ModelState({ model, megabytes, send }: Props) {
  switch (model.kind) {
    case "ready":
      return <p>Model giọng đã sẵn sàng ({megabytes} MB).</p>;
    case "missing":
      return (
        <>
          <p>Cần tải model giọng ({megabytes} MB) một lần để tạo âm thanh. Bạn vẫn soạn kịch bản được.</p>
          <button onClick={() => send({ kind: "downloadModel" })}>Tải model</button>
        </>
      );
    case "downloading":
      return (
        <>
          <p>Đang tải model giọng: {model.percent}%</p>
          <progress value={model.percent} max={100} aria-label="Tiến độ tải model" />
          <button onClick={() => send({ kind: "cancelDownload" })}>Dừng</button>
        </>
      );
    case "checking":
      return (
        <>
          <p>Đang đọc thử một câu…</p>
          <progress aria-label="Đang kiểm tra model" />
        </>
      );
    case "failed":
      return (
        <>
          <p>{model.message}</p>
          <button onClick={() => send({ kind: "downloadModel" })}>Tải lại</button>
        </>
      );
  }
}
