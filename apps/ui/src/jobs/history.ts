// Whether any download was ever added: the engine's answer, or jobs seen
// since; tells the All view's first run from a cleared history.

import { createEffect, createSignal } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";

/** `undefined` until the engine answers; a failure leaves it unknown. */
export function createHistory(api: Pick<EngineApi, "engineStatus">, hasJobs: () => boolean, onFailure: (error: unknown) => void) {
  const [reported, setReported] = createSignal<boolean | undefined>(undefined);
  const [hasSeenJobs, setSeenJobs] = createSignal(false);
  createEffect(() => {
    if (hasJobs()) {
      setSeenJobs(true);
    }
  });
  api.engineStatus().then((status) => setReported(status.hasHadJobs), onFailure);
  return (): boolean | undefined => (hasSeenJobs() ? true : reported());
}
