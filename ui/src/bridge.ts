import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { Action } from "./bindings/Action";
import type { Event } from "./bindings/Event";
import type { Playback } from "./bindings/Playback";
import type { Snapshot } from "./bindings/Snapshot";

type Handlers = { onError: (message: string) => void; onGenerated: (conversation: string) => void };

/** Everything the UI knows comes from Rust through this hook. */
export function useApp({ onError, onGenerated }: Handlers) {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [playback, setPlayback] = useState<Playback | null>(null);

  useEffect(() => {
    const ready = listen<Event>("app", ({ payload }) => {
      if (payload.kind === "state") setSnapshot(payload.value);
      else if (payload.kind === "playback") setPlayback(payload.value);
      else if (payload.kind === "generated") onGenerated(payload.value);
      else onError(payload.value);
    });
    ready.then(() => invoke("dispatch", { action: { kind: "refresh" } })).catch((e) => onError(String(e)));
    return () => void ready.then((stop) => stop());
  }, [onError, onGenerated]);

  return { snapshot, playback };
}

/** Resolves to false when Rust refused the action; the reason has already been shown. */
export type Send = (action: Action) => Promise<boolean>;

export const makeSend =
  (onError: (message: string) => void): Send =>
  async (action) => {
    try {
      await invoke("dispatch", { action });
      return true;
    } catch (e) {
      onError(String(e));
      return false;
    }
  };

export const exportAudio = () => invoke<string | null>("export");
