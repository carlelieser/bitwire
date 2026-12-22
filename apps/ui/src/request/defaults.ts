// The connection count a job uses when it has none of its own.

import { createSignal } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";

/** `connections.per_job`, for the field's "Use default ({n})"; the field says only "Default" until it is known or when the engine does not say. */
export function createDefaultConnections(api: EngineApi): () => number | undefined {
  const [count, setCount] = createSignal<number | undefined>(undefined);
  api.settingsGet().then(
    (view) => setCount(view["connections.per_job"]),
    () => setCount(undefined),
  );
  return count;
}
