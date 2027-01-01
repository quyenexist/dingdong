import type { LineView } from "./bindings/LineView";
import { useStrings } from "./strings";

export const needsAttention = (line: LineView) =>
  !line.ready || line.unknown.length > 0 || (line.check?.misheard.length ?? 0) > 0;

/** Everything about a line the user may want to fix. */
export function Warnings({ line }: { line: LineView }) {
  const t = useStrings();
  const { check, error, unknown } = line;
  return (
    <>
      {error && <p className="note error">⚠ {error}</p>}
      {unknown.length > 0 && <p className="note">⚠ {t.spelled(unknown.join(", "))}</p>}
      {check && check.misheard.length > 0 && (
        <p className="note sound" title={t.misheardHint}>
          ⚠ {t.misheard(check.misheard.join(", "))}. {t.heard(check.heard)}
        </p>
      )}
    </>
  );
}
