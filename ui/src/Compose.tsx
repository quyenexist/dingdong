import { useEffect, useRef, useState } from "react";
import type { Brief } from "./bindings/Brief";
import type { ConversationView } from "./bindings/ConversationView";
import type { LineView } from "./bindings/LineView";
import type { Playback } from "./bindings/Playback";
import type { Snapshot } from "./bindings/Snapshot";
import type { Send } from "./bridge";
import { BreakInput, insertBreak } from "./BreakInput";
import { BreakIcon, PenIcon, SyncIcon } from "./Icons";
import { SpeakerIcon } from "./Speaker";
import { SpeakerCard } from "./SpeakerCard";
import { useStrings } from "./strings";
import { Warnings } from "./Warnings";
import { Words } from "./Words";
import { Writer } from "./Writer";

type Props = {
  snapshot: Snapshot;
  conversation: ConversationView;
  playback: Playback | null;
  editing: number | null;
  setEditing: (id: number | null) => void;
  send: Send;
};

export function Compose({ snapshot, conversation, playback, editing, setEditing, send }: Props) {
  const t = useStrings();
  const { speakers, lines } = conversation;
  const [dragged, setDragged] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const list = useRef<HTMLOListElement>(null);
  // Kept here so that closing the panel does not lose what was typed.
  const [writerOpen, setWriterOpen] = useState(snapshot.writing !== null);
  const [asking, setAsking] = useState(false);
  const [brief, setBrief] = useState<Brief>({
    topic: "",
    language: "chinese",
    level: "beginner",
    speakers: speakers.length,
    length: "short",
  });

  // Follow the script while adding lines, but not when one is deleted or edited, or the whole script is replaced.
  const count = useRef(lines.length);
  const first = useRef(lines[0]?.id);
  useEffect(() => {
    if (lines[0]?.id !== first.current) list.current?.scrollTo({ top: 0 });
    else if (lines.length > count.current) list.current?.lastElementChild?.scrollIntoView({ block: "nearest" });
    count.current = lines.length;
    first.current = lines[0]?.id;
  }, [lines]);

  return (
    <div className={writerOpen ? "compose writing" : "compose"}>
      <aside className="speakers" aria-label={t.speakers}>
        {speakers.map((s, i) => (
          <SpeakerCard key={i} index={i} speaker={s} snapshot={snapshot} playback={playback} send={send} />
        ))}
        {speakers.length < 3 && (
          <button className="add-speaker" onClick={() => send({ kind: "addSpeaker" })}>
            ＋ {t.addSpeaker}
          </button>
        )}
      </aside>
      <section className="script" aria-label={t.script}>
        <header className="script-head">
          <h2>{t.script}</h2>
          <button aria-expanded={writerOpen} onClick={() => setWriterOpen(!writerOpen)}>
            <PenIcon />
            {t.writeWithAi}
          </button>
        </header>
        {lines.length > 0 && <AudioStatus snapshot={snapshot} conversation={conversation} send={send} />}
        {lines.length === 0 ? (
          <div className="empty">
            <p>{t.scriptHint}</p>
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
        <Composer conversation={conversation} send={send} />
      </section>
      {writerOpen && (
        <Writer
          snapshot={snapshot}
          brief={brief}
          setBrief={setBrief}
          asking={asking}
          setAsking={setAsking}
          send={send}
          onClose={() => setWriterOpen(false)}
        />
      )}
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
  const t = useStrings();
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
        title={t.dragLine}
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
      <button className="badge" title={t.changeSpeaker(name)} aria-label={t.changeSpeaker(name)} onClick={p.onNextSpeaker}>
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
            title={t.clickToEdit}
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
        <Warnings line={line} />
      </div>
      <button
        className="icon"
        disabled={!line.ready}
        aria-label={t.playFromHere}
        title={line.ready ? t.playFromHere : t.noAudio}
        onClick={() => send({ kind: "play", line: line.id })}
      >
        ▶
      </button>
      <button className="icon delete" aria-label={t.deleteLine} title={t.deleteLine} onClick={() => send({ kind: "removeLine", id: line.id })}>
        ✕
      </button>
    </li>
  );
}

function LineEditor({ text, onSave, onCancel }: { text: string; onSave: (text: string) => void; onCancel: () => void }) {
  const t = useStrings();
  const [value, setValue] = useState(text);
  const ref = useRef<HTMLTextAreaElement>(null);
  const cancelled = useRef(false);
  useEffect(() => {
    const input = ref.current;
    input?.focus();
    input?.setSelectionRange(input.value.length, input.value.length);
  }, []);
  return (
    <BreakInput
      inputRef={ref}
      className="line-editor"
      aria-label={t.editLine}
      value={value}
      onValue={setValue}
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
      onBlur={() => !cancelled.current && onSave(value)}
    />
  );
}

function Composer({ conversation, send }: { conversation: ConversationView; send: Send }) {
  const t = useStrings();
  const input = useRef<HTMLTextAreaElement>(null);
  const [text, setText] = useState("");
  const { speakers, writingAs } = conversation;

  const add = async () => {
    if (text.trim() && (await send({ kind: "addText", text }))) setText("");
  };

  return (
    <div className="composer">
      <div className="composer-row">
        <div className="speaker-switch" role="group" aria-label={t.writeFor}>
          {speakers.map((s, i) => (
            <button
              key={i}
              className={`badge speaker-${i + 1}`}
              aria-pressed={i === writingAs}
              aria-label={t.writeForName(s.name)}
              title={`${s.name} (⌘${i + 1})`}
              onClick={() => send({ kind: "writeAs", index: i })}
            >
              <SpeakerIcon />
            </button>
          ))}
        </div>
        <span className="divider" />
        <button
          className="icon"
          aria-label={t.addBreak}
          title={`${t.addBreak} ( / )`}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => input.current && insertBreak(input.current)}
        >
          <BreakIcon />
        </button>
      </div>
      <div className="composer-row">
        <BreakInput
          inputRef={input}
          className="composer-input"
          autoFocus
          value={text}
          onValue={setText}
          placeholder={t.placeholder(speakers[writingAs].name)}
          aria-label={t.newLine}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (e.key === "Enter" && !e.shiftKey && !e.metaKey) {
              e.preventDefault();
              void add();
            }
          }}
        />
        <button onClick={add} disabled={!text.trim()}>
          {t.add}
        </button>
      </div>
    </div>
  );
}

/** What is left to do before every line can be heard, with the button that does it. */
function AudioStatus({ snapshot, conversation, send }: { snapshot: Snapshot; conversation: ConversationView; send: Send }) {
  const t = useStrings();
  const { pending, unchecked, id } = conversation;
  const generating = snapshot.generating?.conversation === id ? snapshot.generating : null;
  const busyElsewhere = !!snapshot.generating && !generating;
  const action = pending === 0 && unchecked > 0 ? t.checkAudio : t.createAudio;

  return (
    <div className="audio-status">
      <span role="status">
        {generating
          ? t.creating(generating.done, generating.total)
          : busyElsewhere
            ? t.busyElsewhere
            : pending > 0
              ? t.pending(pending)
              : unchecked > 0
                ? t.unchecked(unchecked)
                : t.audioReady}
      </span>
      {generating ? (
        <button className="icon" aria-label={t.cancel} title={t.cancel} onClick={() => send({ kind: "cancelGenerate" })}>
          ✕
        </button>
      ) : (
        <button
          className="icon"
          aria-label={action}
          title={`${action} (⌘ Enter)`}
          disabled={busyElsewhere || snapshot.voiceModel.status.kind !== "ready"}
          onClick={() => send({ kind: "generate" })}
        >
          <SyncIcon />
        </button>
      )}
    </div>
  );
}
