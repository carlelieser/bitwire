import { createSignal } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";

/** The field says only "Default" until this is known or when the engine does not say. */
export function createDefaultConnections(api: EngineApi): () => number | undefined {
  const [count, setCount] = createSignal<number | undefined>(undefined);
  api.settingsGet().then(
    (view) => setCount(view["connections.per_job"]),
    () => setCount(undefined),
  );
  return count;
}
