import { useEffect, useRef, useState } from "react";
import type { ConversationView } from "./bindings/ConversationView";
import type { LineView } from "./bindings/LineView";
import type { Playback } from "./bindings/Playback";
import type { Snapshot } from "./bindings/Snapshot";
import type { Send } from "./bridge";
import { SpeakerIcon } from "./Speaker";
import { SpeakerCard } from "./SpeakerCard";
import { Words } from "./Words";

type Props = {
  snapshot: Snapshot;
  conversation: ConversationView;
  playback: Playback | null;
  editing: number | null;
  setEditing: (id: number | null) => void;
  send: Send;
};

export function Compose({ snapshot, conversation, playback, editing, setEditing, send }: Props) {
  const { speakers, lines } = conversation;
  const [dragged, setDragged] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const list = useRef<HTMLOListElement>(null);

  // Follow the script while adding lines, but not when one is deleted or edited.
  const count = useRef(lines.length);
  useEffect(() => {
    if (lines.length > count.current) list.current?.lastElementChild?.scrollIntoView({ block: "nearest" });
    count.current = lines.length;
  }, [lines.length]);

  return (
    <div className="compose">
      <aside className="speakers" aria-label="Người nói">
        {speakers.map((s, i) => (
          <SpeakerCard key={i} index={i} speaker={s} snapshot={snapshot} playback={playback} send={send} />
        ))}
        {speakers.length < 3 && (
          <button className="add-speaker" onClick={() => send({ kind: "addSpeaker" })}>
            ＋ Thêm người nói
          </button>
        )}
      </aside>
      <section className="script" aria-label="Lời thoại">
        {lines.length === 0 ? (
          <div className="empty">
            <p>Gõ câu đầu tiên ở ô bên dưới, hoặc dán cả kịch bản:</p>
            <pre>{"Lan: 你好，你想喝什么？\nTom: A latte, please."}</pre>
          </div>
        ) : (
          <ol ref={list} className="lines">
            {lines.map((line, i) => (
              <Line
                key={line.id}
                line={line}
                name={speakers[line.speaker].name}
                pinyin={snapshot.settings.showPinyin}
                editing={editing === line.id}
                dropTarget={over === i && dragged !== line.id}
                onEdit={(on) => setEditing(on ? line.id : null)}
                onNextSpeaker={() =>
                  send({ kind: "setLineSpeaker", id: line.id, speaker: (line.speaker + 1) % speakers.length })
                }
                onMove={(step) => {
                  if (i + step >= 0) void send({ kind: "moveLine", id: line.id, to: i + step });
                }}
                onDrag={(on) => {
                  setDragged(on ? line.id : null);
                  if (!on) setOver(null);
                }}
                onOver={() => dragged !== null && setOver(i)}
                onDrop={() => dragged !== null && send({ kind: "moveLine", id: dragged, to: i })}
                send={send}
              />
            ))}
          </ol>
        )}
        <Composer snapshot={snapshot} conversation={conversation} send={send} />
      </section>
    </div>
  );
}

type LineProps = {
  line: LineView;
  name: string;
  pinyin: boolean;
  editing: boolean;
  dropTarget: boolean;
  onEdit: (on: boolean) => void;
  onNextSpeaker: () => void;
  onMove: (step: number) => void;
  onDrag: (on: boolean) => void;
  onOver: () => void;
  onDrop: () => void;
  send: Send;
};

function Line(p: LineProps) {
  const { line, name, editing, send } = p;
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (editing) row.current?.scrollIntoView({ block: "nearest" });
  }, [editing]);

  return (
    <li
      ref={row}
      className={`line speaker-${line.speaker + 1}${p.dropTarget ? " drop" : ""}`}
      onDragOver={(e) => {
        e.preventDefault();
        p.onOver();
      }}
      onDrop={(e) => {
        e.preventDefault();
        p.onDrop();
      }}
    >
      <span
        className="handle"
        draggable
        title="Kéo để đổi thứ tự"
        aria-hidden="true"
        onDragStart={(e) => {
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", String(line.id));
          if (row.current) e.dataTransfer.setDragImage(row.current, 12, 12);
          p.onDrag(true);
        }}
        onDragEnd={() => p.onDrag(false)}
      >
        ⠿
      </span>
      <button className="badge" title={`${name}. Bấm để đổi người nói`} aria-label={`${name}. Đổi người nói`} onClick={p.onNextSpeaker}>
        <SpeakerIcon />
      </button>
      <div className="line-body">
        {editing ? (
          <LineEditor
            text={line.text}
            onSave={async (text) => {
              if (text === line.text || (await send({ kind: "editLine", id: line.id, text }))) p.onEdit(false);
            }}
            onCancel={() => p.onEdit(false)}
          />
        ) : (
          <div
            className="line-text"
            role="button"
            tabIndex={0}
            title="Bấm để sửa"
            onClick={() => p.onEdit(true)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.metaKey) {
                e.preventDefault();
                p.onEdit(true);
              } else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
                e.preventDefault();
                p.onMove(e.key === "ArrowUp" ? -1 : 1);
              }
            }}
          >
            <Words tokens={line.tokens} pinyin={p.pinyin} onBreak={(at) => send({ kind: "toggleBreak", id: line.id, at })} />
          </div>
        )}
        {line.error && <p className="note error">⚠ {line.error}</p>}
        {line.unknown.length > 0 && <p className="note">⚠ Không có trong từ điển, sẽ đọc từng chữ cái: {line.unknown.join(", ")}</p>}
      </div>
      <button
        className="icon"
        disabled={!line.ready}
        aria-label="Nghe từ câu này"
        title={line.ready ? "Nghe từ câu này" : "Chưa có âm thanh"}
        onClick={() => send({ kind: "play", line: line.id })}
      >
        ▶
      </button>
      <button className="icon delete" aria-label="Xóa câu" title="Xóa câu" onClick={() => send({ kind: "removeLine", id: line.id })}>
        ✕
      </button>
    </li>
  );
}

function LineEditor({ text, onSave, onCancel }: { text: string; onSave: (text: string) => void; onCancel: () => void }) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const cancelled = useRef(false);
  useEffect(() => {
    const input = ref.current;
    input?.focus();
    input?.setSelectionRange(text.length, text.length);
  }, [text]);
  return (
    <textarea
      ref={ref}
      className="line-editor"
      aria-label="Sửa câu"
      defaultValue={text}
      rows={1}
      onKeyDown={(e) => {
        // Enter also confirms a word in the Chinese input method; that one must not save.
        if (e.nativeEvent.isComposing || e.keyCode === 229) return;
        if (e.key === "Enter" && !e.metaKey) {
          e.preventDefault();
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          cancelled.current = true;
          onCancel();
        }
      }}
      onBlur={(e) => !cancelled.current && onSave(e.currentTarget.value)}
    />
  );
}

function Composer({ snapshot, conversation, send }: { snapshot: Snapshot; conversation: ConversationView; send: Send }) {
  const [text, setText] = useState("");
  const { speakers, writingAs, lines, pending, id } = conversation;
  const generating = snapshot.generating?.conversation === id ? snapshot.generating : null;
  const busyElsewhere = !!snapshot.generating && !generating;

  const add = async () => {
    if (text.trim() && (await send({ kind: "addText", text }))) setText("");
  };

  return (
    <div className="composer">
      <div className="composer-row">
        <div className="speaker-switch" role="group" aria-label="Viết cho">
          {speakers.map((s, i) => (
            <button
              key={i}
              className={`badge speaker-${i + 1}`}
              aria-pressed={i === writingAs}
              aria-label={`Viết cho ${s.name}`}
              title={`${s.name} (⌘${i + 1})`}
              onClick={() => send({ kind: "writeAs", index: i })}
            >
              <SpeakerIcon />
            </button>
          ))}
        </div>
        <textarea
          autoFocus
          value={text}
          rows={Math.min(6, text.split("\n").length)}
          placeholder={`${speakers[writingAs].name} nói gì? Enter để thêm`}
          aria-label="Câu mới"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (e.key === "Enter" && !e.shiftKey && !e.metaKey) {
              e.preventDefault();
              void add();
            }
          }}
        />
        <button onClick={add} disabled={!text.trim()}>
          Thêm
        </button>
      </div>
      <div className="composer-row end">
        <span className="progress-text" role="status">
          {generating
            ? `Đang tạo ${generating.done}/${generating.total} câu`
            : busyElsewhere
              ? "Đang tạo âm thanh cho hội thoại khác"
              : lines.length > 0 && (pending === 0 ? "Âm thanh đã đủ" : `${pending} câu chưa có âm thanh`)}
        </span>
        {generating ? (
          <button className="wide" onClick={() => send({ kind: "cancelGenerate" })}>
            Hủy
          </button>
        ) : (
          <button
            className="primary wide"
            title="⌘ Enter"
            disabled={lines.length === 0 || busyElsewhere || snapshot.model.kind !== "ready"}
            onClick={() => send({ kind: "generate" })}
          >
            Tạo âm thanh
          </button>
        )}
      </div>
    </div>
  );
}
