import type { ProviderView } from "./bindings/ProviderView";
import type { Send } from "./bridge";
import { useStrings } from "./strings";

/** Whether an AI program can be used, and the command to run when it cannot. */
export function ProviderHelp({ view, send }: { view: ProviderView; send: Send }) {
  const t = useStrings();
  const { name, status } = view;
  switch (status.kind) {
    case "checking":
      return <p className="note">{t.checkingProvider}</p>;
    case "ready":
      return <p className="note">{t.providerReady}</p>;
    default:
      return (
        <>
          <p className="note">{status.kind === "missing" ? t.providerMissing(name) : t.providerSignedOut(name)}</p>
          <code className="command">{status.command}</code>
          <button className="link" onClick={() => send({ kind: "checkProviders" })}>
            {t.checkAgain}
          </button>
        </>
      );
  }
}
