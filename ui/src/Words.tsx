import type { Token } from "./bindings/Token";
import { useStrings } from "./strings";

type Props = { tokens: Token[]; pinyin: boolean; onBreak?: (at: number) => void };

/** A line of text with pinyin above and faint marks at the light pauses. */
export function Words({ tokens, pinyin, onBreak }: Props) {
  const t = useStrings();
  return (
    <span className={pinyin ? "words with-pinyin" : "words"} lang="zh">
      {tokens.map((token, i) => {
        if (token.is_break) {
          return <Mark key={token.at} at={token.at} onBreak={onBreak} />;
        }
        const canBreak = onBreak && i > 0 && !tokens[i - 1].is_break && /[\p{L}\p{N}]/u.test(token.text[0]);
        const isLatin = !token.pinyin && /^\p{L}/u.test(token.text);
        const spaced = [isLatin && tokens[i - 1]?.pinyin && "after-han", isLatin && tokens[i + 1]?.pinyin && "before-han"];
        return (
          <span key={token.at} className={["word", ...spaced].filter(Boolean).join(" ")}>
            {canBreak && (
              <span
                className="gap"
                title={t.addBreak}
                onClick={(e) => {
                  e.stopPropagation();
                  onBreak(token.at);
                }}
              />
            )}
            {pinyin && token.pinyin ? (
              <ruby>
                {token.text}
                <rt lang="zh-Latn">{token.pinyin}</rt>
              </ruby>
            ) : (
              token.text
            )}
          </span>
        );
      })}
    </span>
  );
}

function Mark({ at, onBreak }: { at: number; onBreak?: (at: number) => void }) {
  const t = useStrings();
  if (!onBreak) return null;
  return (
    <span
      className="mark"
      title={t.removeBreak}
      onClick={(e) => {
        e.stopPropagation();
        onBreak(at);
      }}
    />
  );
}
