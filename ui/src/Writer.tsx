import { useEffect, useRef } from "react";
import type { Brief } from "./bindings/Brief";
import type { Length } from "./bindings/Length";
import type { Level } from "./bindings/Level";
import type { ScriptLanguage } from "./bindings/ScriptLanguage";
import type { Snapshot } from "./bindings/Snapshot";
import type { WritingView } from "./bindings/WritingView";
import type { Send } from "./bridge";
import { ProviderHelp } from "./ProviderHelp";
import { SpeakerIcon } from "./Speaker";
import { useStrings } from "./strings";
import { Words } from "./Words";

type Props = {
  snapshot: Snapshot;
  brief: Brief;
  setBrief: (brief: Brief) => void;
  /** Show the request again although there is a script. */
  asking: boolean;
  setAsking: (asking: boolean) => void;
  send: Send;
  onClose: () => void;
};

/** Side panel where an AI writes the script. The conversation changes only when the user takes the result. */
export function Writer(p: Props) {
  const t = useStrings();
  const { snapshot, send, setAsking } = p;
  const { writing } = snapshot;
  useEffect(() => {
    void send({ kind: "checkProviders" });
  }, [send]);

  const showsResult = !!writing && (writing.stage !== null || (writing.usable && !p.asking));
  return (
    <aside
      className="writer"
      aria-label={t.writeWithAi}
      onKeyDown={(e) => {
        if (e.key === "Escape") p.onClose();
      }}
    >
      <header className="writer-head">
        <h2>{t.writeWithAi}</h2>
        <button className="icon" aria-label={t.close} title={t.close} onClick={p.onClose}>
          ✕
        </button>
      </header>
      {showsResult ? (
        <Result
          writing={writing}
          pinyin={snapshot.settings.showPinyin}
          send={send}
          onAsk={() => setAsking(true)}
          onUse={async () => {
            if (await send({ kind: "useDraft" })) p.onClose();
          }}
        />
      ) : (
        <Request {...p} />
      )}
    </aside>
  );
}

function Request({ snapshot, brief, setBrief, setAsking, send }: Props) {
  const t = useStrings();
  const { providers, settings, writing, writingElsewhere } = snapshot;
  const provider = providers.find((v) => v.provider === settings.provider);
  const accounts = provider?.accounts ?? [];
  const account = accounts.find((a) => a.id === settings.claudeAccount) ?? (accounts.length === 1 ? accounts[0] : null);
  const ready = provider?.status.kind === "ready" && (settings.provider !== "claude" || !!account);
  const canWrite = ready && !writingElsewhere && brief.topic.trim() !== "";

  const write = async () => {
    if (canWrite && (await send({ kind: "writeScript", brief }))) setAsking(false);
  };
  const choice = <K extends "language" | "level" | "length">(key: K, label: string, options: [Brief[K], string][]) => (
    <label className="field">
      <span>{label}</span>
      <select value={brief[key]} onChange={(e) => setBrief({ ...brief, [key]: e.target.value as Brief[K] })}>
        {options.map(([value, name]) => (
          <option key={value} value={value}>
            {name}
          </option>
        ))}
      </select>
    </label>
  );

  return (
    <>
      <div className="writer-body form">
        {writing?.error && (
          <p className="note error" role="alert">
            {writing.error}
          </p>
        )}
        <label className="field tall">
          <span>{t.topic}</span>
          <textarea
            autoFocus
            rows={4}
            value={brief.topic}
            placeholder={t.topicHint}
            onChange={(e) => setBrief({ ...brief, topic: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === "Enter" && e.metaKey) {
                // Elsewhere on this screen these keys create the audio.
                e.preventDefault();
                e.stopPropagation();
                void write();
              }
            }}
          />
        </label>
        {choice<"language">("language", t.scriptLanguage, [
          ["chinese", t.chinese],
          ["english", t.english],
          ["mixed", t.mixed],
        ] satisfies [ScriptLanguage, string][])}
        {choice<"level">("level", t.level, [
          ["beginner", t.beginner],
          ["intermediate", t.intermediate],
          ["advanced", t.advanced],
        ] satisfies [Level, string][])}
        <label className="field">
          <span>{t.speakers}</span>
          <select value={brief.speakers} onChange={(e) => setBrief({ ...brief, speakers: Number(e.target.value) })}>
            {[1, 2, 3].map((n) => (
              <option key={n}>{n}</option>
            ))}
          </select>
        </label>
        {choice<"length">("length", t.length, [
          ["short", t.aboutLines(8)],
          ["medium", t.aboutLines(16)],
          ["long", t.aboutLines(30)],
        ] satisfies [Length, string][])}
        <label className="field">
          <span>{t.writtenBy}</span>
          <select
            value={settings.provider}
            onChange={(e) => {
              const picked = providers.find((v) => v.provider === e.target.value);
              if (picked) void send({ kind: "setProvider", provider: picked.provider });
            }}
          >
            {providers.map((v) => (
              <option key={v.provider} value={v.provider}>
                {v.name}
              </option>
            ))}
          </select>
        </label>
        {settings.provider === "claude" && accounts.length > 1 && (
          <label className="field tall">
            <span>{t.account}</span>
            <select value={account?.id ?? ""} onChange={(e) => send({ kind: "setClaudeAccount", id: e.target.value })}>
              {!account && (
                <option value="" disabled>
                  {t.chooseAccount}
                </option>
              )}
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.label}
                </option>
              ))}
            </select>
          </label>
        )}
        {/* Keeps its height, so nothing moves when the check is done. */}
        <div className="provider-state">
          {provider && <ProviderHelp view={provider} send={send} />}
          {writingElsewhere && <p className="note">{t.writingElsewhere}</p>}
        </div>
      </div>
      <footer className="writer-foot">
        {writing?.usable && <button onClick={() => setAsking(false)}>{t.backToScript}</button>}
        <button className="primary" disabled={!canWrite} title={`${t.write} (⌘ Enter)`} onClick={write}>
          {t.write}
        </button>
      </footer>
    </>
  );
}

type ResultProps = { writing: WritingView; pinyin: boolean; send: Send; onAsk: () => void; onUse: () => void };

function Result({ writing, pinyin, send, onAsk, onUse }: ResultProps) {
  const t = useStrings();
  const { stage, lines, speakers, title, error } = writing;
  const body = useRef<HTMLDivElement>(null);
  const end = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (stage === "drafting") end.current?.scrollIntoView({ block: "nearest" });
    else if (stage === null) body.current?.scrollTo({ top: 0 });
  }, [lines.length, stage]);

  return (
    <>
      <div className="writer-status" role="status">
        {stage ? t.stages[stage] : error ? t.notReviewed(error) : t.scriptReady}
        <progress className={stage ? undefined : "idle"} aria-label={stage ? t.stages[stage] : undefined} />
      </div>
      <div ref={body} className="writer-body">
        {title && <h3>{title}</h3>}
        <ol>
          {lines.map((line, i) => (
            <li key={i} ref={i === lines.length - 1 ? end : undefined} className={`draft-line speaker-${line.speaker + 1}`}>
              <span className="badge" title={speakers[line.speaker]}>
                <SpeakerIcon />
              </span>
              <Words tokens={line.tokens} pinyin={pinyin} />
            </li>
          ))}
        </ol>
      </div>
      <footer className="writer-foot">
        {stage ? (
          <button onClick={() => send({ kind: "cancelWriting" })}>{writing.usable ? t.skipReview : t.cancel}</button>
        ) : (
          <>
            <button onClick={onAsk}>{t.askAgain}</button>
            <button className="primary" title={t.useScriptHint} onClick={onUse}>
              {t.useScript}
            </button>
          </>
        )}
      </footer>
    </>
  );
}
