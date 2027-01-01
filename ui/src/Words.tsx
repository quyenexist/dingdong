import type { Token } from "./bindings/Token";

type Props = { tokens: Token[]; pinyin: boolean; onBreak?: (at: number) => void };

/** A line of text with pinyin above and faint marks at the light pauses. */
export function Words({ tokens, pinyin, onBreak }: Props) {
  return (
    <span className={pinyin ? "words with-pinyin" : "words"} lang="zh">
      {tokens.map((t, i) => {
        if (t.is_break) {
          return <Mark key={t.at} at={t.at} onBreak={onBreak} />;
        }
        const canBreak = onBreak && i > 0 && !tokens[i - 1].is_break && /[\p{L}\p{N}]/u.test(t.text[0]);
        const isLatin = !t.pinyin && /^\p{L}/u.test(t.text);
        const spaced = [isLatin && tokens[i - 1]?.pinyin && "after-han", isLatin && tokens[i + 1]?.pinyin && "before-han"];
        return (
          <span key={t.at} className={["word", ...spaced].filter(Boolean).join(" ")}>
            {canBreak && (
              <span
                className="gap"
                title="Thêm chỗ ngắt nhẹ"
                onClick={(e) => {
                  e.stopPropagation();
                  onBreak(t.at);
                }}
              />
            )}
            {pinyin && t.pinyin ? (
              <ruby>
                {t.text}
                <rt lang="zh-Latn">{t.pinyin}</rt>
              </ruby>
            ) : (
              t.text
            )}
          </span>
        );
      })}
    </span>
  );
}

function Mark({ at, onBreak }: { at: number; onBreak?: (at: number) => void }) {
  if (!onBreak) return null;
  return (
    <span
      className="mark"
      title="Bỏ chỗ ngắt"
      onClick={(e) => {
        e.stopPropagation();
        onBreak(at);
      }}
    />
  );
}
