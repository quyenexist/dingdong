import { useState } from "react";
import type { Playback } from "./bindings/Playback";
import type { Snapshot } from "./bindings/Snapshot";
import type { SpeakerView } from "./bindings/SpeakerView";
import type { Send } from "./bridge";
import { Dialog } from "./Dialog";
import { SpeakerIcon } from "./Speaker";
import { type Strings, useStrings } from "./strings";

const SPEEDS = [
  ["slow", 0.75],
  ["medium", 0.85],
  ["fast", 1],
] as const;

type Props = { index: number; speaker: SpeakerView; snapshot: Snapshot; playback: Playback | null; send: Send };

export function SpeakerCard({ index, speaker, snapshot, playback, send }: Props) {
  const t = useStrings();
  const [picking, setPicking] = useState(false);
  const voice = snapshot.voices.find((v) => v.id === speaker.voice);
  const { name, speed } = speaker;
  const update = (change: Partial<Pick<SpeakerView, "name" | "voice" | "speed">>) =>
    send({ kind: "updateSpeaker", index, name, voice: speaker.voice, speed, ...change });

  return (
    <section className={`card speaker-${index + 1}`} aria-label={t.speaker(index + 1)}>
      <div className="card-head">
        <span className="badge">
          <SpeakerIcon />
        </span>
        <input
          key={name}
          className="speaker-name"
          aria-label={t.speakerName(index + 1)}
          defaultValue={name}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          onBlur={async (e) => {
            const input = e.currentTarget;
            if (input.value !== name && !(await update({ name: input.value }))) input.value = name;
          }}
        />
        {speaker.removable && (
          <button className="icon" aria-label={t.remove(name)} onClick={() => send({ kind: "removeSpeaker", index })}>
            ✕
          </button>
        )}
      </div>
      <button className="voice-button" onClick={() => setPicking(true)}>
        <span>{voice?.name}</span>
        <small>{voice && describe(voice, t)}</small>
      </button>
      <div className="speeds" role="group" aria-label={t.speed(name)}>
        {SPEEDS.map(([label, value]) => (
          <button key={label} className="chip" aria-pressed={speed === value} onClick={() => update({ speed: value })}>
            {t[label]}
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
          aria-label={t.fineSpeed(name)}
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

const describe = (v: { lang: string; female: boolean }, t: Strings) =>
  `${v.lang === "zh" ? t.chinese : v.lang === "en-US" ? t.americanEnglish : t.britishEnglish} · ${v.female ? t.female : t.male}`;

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
  const t = useStrings();
  const isEnglish = !selected.startsWith("z");
  const [lang, setLang] = useState<"zh" | "en">(isEnglish ? "en" : "zh");
  const [gender, setGender] = useState<"all" | "female" | "male">("all");
  const voices = snapshot.voices.filter(
    (v) => v.lang.startsWith(lang) && (gender === "all" || v.female === (gender === "female")),
  );
  const ready = snapshot.voiceModel.status.kind === "ready";
  return (
    <Dialog title={t.chooseVoice} onClose={onClose}>
      <div className="filters">
        <button className="chip" aria-pressed={lang === "zh"} onClick={() => setLang("zh")}>
          {t.chinese}
        </button>
        <button className="chip" aria-pressed={lang === "en"} onClick={() => setLang("en")}>
          {t.english}
        </button>
        <span className="divider" />
        <button className="chip" aria-pressed={gender === "female"} onClick={() => setGender(gender === "female" ? "all" : "female")}>
          {t.female}
        </button>
        <button className="chip" aria-pressed={gender === "male"} onClick={() => setGender(gender === "male" ? "all" : "male")}>
          {t.male}
        </button>
      </div>
      <p className="hint">
        {lang === "zh"
          ? t.chineseVoiceHint
          : t.englishVoiceHint}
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
                aria-label={playing ? t.stopPreview(v.name) : t.preview(v.name)}
                onClick={() => send(playing ? { kind: "stop" } : { kind: "previewVoice", voice: v.id, speed })}
              >
                {preparing ? "…" : playing ? "■" : "▶"}
              </button>
              <button className="pick" aria-pressed={v.id === selected} onClick={() => onPick(v.id)}>
                <span>{v.name}</span>
                <small>{describe(v, t)}</small>
              </button>
            </li>
          );
        })}
      </ul>
      {!ready && <p className="hint">{t.previewNeedsModel}</p>}
      <div className="actions">
        <button className="primary" onClick={onClose}>
          {t.done}
        </button>
      </div>
    </Dialog>
  );
}
