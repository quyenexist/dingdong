import { useState } from "react";
import type { Playback } from "./bindings/Playback";
import type { Snapshot } from "./bindings/Snapshot";
import type { SpeakerView } from "./bindings/SpeakerView";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";
import { SpeakerIcon } from "./Speaker";

const SPEEDS = [
  ["Chậm", 0.75],
  ["Vừa", 0.85],
  ["Nhanh", 1],
] as const;

type Props = { index: number; speaker: SpeakerView; snapshot: Snapshot; playback: Playback | null; send: Send };

export function SpeakerCard({ index, speaker, snapshot, playback, send }: Props) {
  const [picking, setPicking] = useState(false);
  const voice = snapshot.voices.find((v) => v.id === speaker.voice);
  const { name, speed } = speaker;
  const update = (change: Partial<Pick<SpeakerView, "name" | "voice" | "speed">>) =>
    send({ kind: "updateSpeaker", index, name, voice: speaker.voice, speed, ...change });

  return (
    <section className={`card speaker-${index + 1}`} aria-label={`Người nói ${index + 1}`}>
      <div className="card-head">
        <span className="badge">
          <SpeakerIcon />
        </span>
        <input
          key={name}
          className="speaker-name"
          aria-label={`Tên người nói ${index + 1}`}
          defaultValue={name}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          onBlur={async (e) => {
            const input = e.currentTarget;
            if (input.value !== name && !(await update({ name: input.value }))) input.value = name;
          }}
        />
        {speaker.removable && (
          <button className="icon" aria-label={`Bỏ ${name}`} onClick={() => send({ kind: "removeSpeaker", index })}>
            ✕
          </button>
        )}
      </div>
      <button className="voice-button" onClick={() => setPicking(true)}>
        <span>{voice?.name}</span>
        <small>{voice && describe(voice)}</small>
      </button>
      <div className="speeds" role="group" aria-label={`Tốc độ của ${name}`}>
        {SPEEDS.map(([label, value]) => (
          <button key={label} className="chip" aria-pressed={speed === value} onClick={() => update({ speed: value })}>
            {label}
          </button>
        ))}
      </div>
      <div className="speed-fine">
        <input
          type="range"
          min={0.5}
          max={1.5}
          step={0.05}
          value={speed}
          aria-label={`Tốc độ chi tiết của ${name}`}
          onChange={(e) => update({ speed: Number(e.target.value) })}
        />
        <output>{speed.toFixed(2)}×</output>
      </div>
      {picking && (
        <VoicePicker
          selected={speaker.voice}
          speed={speed}
          snapshot={snapshot}
          playback={playback}
          send={send}
          onPick={(id) => update({ voice: id })}
          onClose={() => setPicking(false)}
        />
      )}
    </section>
  );
}

const describe = (v: { lang: string; female: boolean }) =>
  `${v.lang === "zh" ? "Tiếng Trung" : v.lang === "en-US" ? "Anh Mỹ" : "Anh Anh"}, ${v.female ? "nữ" : "nam"}`;

type PickerProps = {
  selected: string;
  speed: number;
  snapshot: Snapshot;
  playback: Playback | null;
  send: Send;
  onPick: (id: string) => void;
  onClose: () => void;
};

function VoicePicker({ selected, speed, snapshot, playback, send, onPick, onClose }: PickerProps) {
  const isEnglish = !selected.startsWith("z");
  const [lang, setLang] = useState<"zh" | "en">(isEnglish ? "en" : "zh");
  const [gender, setGender] = useState<"all" | "female" | "male">("all");
  const voices = snapshot.voices.filter(
    (v) => v.lang.startsWith(lang) && (gender === "all" || v.female === (gender === "female")),
  );
  const ready = snapshot.model.kind === "ready";
  return (
    <Dialog title="Chọn giọng" onClose={onClose}>
      <div className="filters">
        <button className="chip" aria-pressed={lang === "zh"} onClick={() => setLang("zh")}>
          Trung
        </button>
        <button className="chip" aria-pressed={lang === "en"} onClick={() => setLang("en")}>
          Anh
        </button>
        <span className="divider" />
        <button className="chip" aria-pressed={gender === "female"} onClick={() => setGender(gender === "female" ? "all" : "female")}>
          Nữ
        </button>
        <button className="chip" aria-pressed={gender === "male"} onClick={() => setGender(gender === "male" ? "all" : "male")}>
          Nam
        </button>
      </div>
      <p className="hint">
        {lang === "zh"
          ? "Giọng Trung đọc được cả tiếng Anh, có chút âm sắc Trung."
          : "Giọng Anh đọc tiếng Trung thường sai. Chỉ dùng cho người nói tiếng Anh."}
      </p>
      <ul className="voices">
        {voices.map((v) => {
          const playing = playback?.voice === v.id;
          const preparing = snapshot.preparingVoice === v.id;
          return (
            <li key={v.id} className={v.id === selected ? "selected" : undefined}>
              <button
                className="icon"
                disabled={!ready}
                aria-busy={preparing}
                aria-label={playing ? `Dừng ${v.name}` : `Nghe thử ${v.name}`}
                onClick={() => send(playing ? { kind: "stop" } : { kind: "previewVoice", voice: v.id, speed })}
              >
                {preparing ? "…" : playing ? "■" : "▶"}
              </button>
              <button className="pick" aria-pressed={v.id === selected} onClick={() => onPick(v.id)}>
                <span>{v.name}</span>
                <small>{describe(v)}</small>
              </button>
            </li>
          );
        })}
      </ul>
      {!ready && <p className="hint">Tải model giọng để nghe thử.</p>}
      <div className="actions">
        <button className="primary" onClick={onClose}>
          Xong
        </button>
      </div>
    </Dialog>
  );
}
