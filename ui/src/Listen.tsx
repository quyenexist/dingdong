import { useEffect, useRef } from "react";
import type { ConversationView } from "./bindings/ConversationView";
import type { Playback } from "./bindings/Playback";
import type { Send } from "./bridge";
import { SpeakerIcon } from "./Speaker";
import { Words } from "./Words";

type Props = {
  conversation: ConversationView;
  playback: Playback | null;
  showPinyin: boolean;
  send: Send;
  onExport: () => void;
  onFix: (line: number) => void;
  onCompose: () => void;
};

const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;

export function Listen({ conversation, playback, showPinyin, send, onExport, onFix, onCompose }: Props) {
  const { speakers, lines, pending } = conversation;
  // A voice sample is not this conversation.
  const track = playback && playback.voice === null ? playback : null;
  const duration = track?.duration ?? conversation.duration;
  const hasAudio = conversation.duration > 0;
  const active = useRef<HTMLLIElement>(null);

  useEffect(() => {
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    active.current?.scrollIntoView({ block: "center", behavior: calm ? "auto" : "smooth" });
  }, [track?.line]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, button, dialog");
      if (e.key !== " " || typing || !hasAudio) return;
      e.preventDefault();
      void send(track ? { kind: track.playing ? "pause" : "resume" } : { kind: "play", line: null });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [hasAudio, send, track]);

  if (!hasAudio) {
    return (
      <div className="empty">
        <p>Hội thoại này chưa có âm thanh.</p>
        <button className="primary" onClick={onCompose}>
          Về màn Soạn
        </button>
      </div>
    );
  }

  return (
    <div className="listen">
      <ol className="chat">
        {lines.map((line, i) => {
          const isActive = track?.line === line.id;
          const firstOfTurn = i === 0 || lines[i - 1].speaker !== line.speaker;
          return (
            <li
              key={line.id}
              ref={isActive ? active : undefined}
              className={`turn speaker-${line.speaker + 1}${line.speaker === 1 ? " right" : ""}${isActive ? " active" : ""}`}
            >
              <span className="badge" style={firstOfTurn ? undefined : { visibility: "hidden" }}>
                <SpeakerIcon />
              </span>
              <div>
                {firstOfTurn && <span className="who">{speakers[line.speaker].name}</span>}
                <button
                  className="bubble"
                  disabled={!line.ready}
                  aria-current={isActive}
                  title={line.ready ? "Nghe từ câu này" : "Câu này chưa có âm thanh"}
                  onClick={() => send({ kind: "play", line: line.id })}
                >
                  <Words tokens={line.tokens} pinyin={showPinyin} />
                </button>
                {(!line.ready || line.unknown.length > 0) && (
                  <p className="note">
                    ⚠ {line.error ?? (line.ready ? `Đọc từng chữ cái: ${line.unknown.join(", ")}` : "Chưa có âm thanh")}{" "}
                    <button className="link" onClick={() => onFix(line.id)}>
                      Sửa
                    </button>
                  </p>
                )}
              </div>
            </li>
          );
        })}
      </ol>
      <footer className="player">
        <button
          className="play"
          aria-label={track?.playing ? "Dừng" : "Phát"}
          onClick={() => send(track ? { kind: track.playing ? "pause" : "resume" } : { kind: "play", line: null })}
        >
          {track?.playing ? "❚❚" : "▶"}
        </button>
        <span className="time">
          {clock(track?.position ?? 0)} / {clock(duration)}
        </span>
        <input
          type="range"
          min={0}
          max={duration}
          step={0.1}
          value={track?.position ?? 0}
          disabled={!track}
          aria-label="Vị trí phát"
          aria-valuetext={clock(track?.position ?? 0)}
          onChange={(e) => send({ kind: "seek", to: Number(e.target.value) })}
        />
        {pending > 0 && <span className="progress-text">{pending} câu chưa có âm thanh</span>}
        <button className="primary" title="⌘ E" onClick={onExport}>
          Xuất file
        </button>
      </footer>
    </div>
  );
}
