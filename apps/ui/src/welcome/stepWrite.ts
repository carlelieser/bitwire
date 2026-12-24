// The writes of the welcome flow: one call to the engine each, with whether it
// is under way, why the engine refused it, and trying the same write again.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineSettingsStore } from "../settings/engine";

export function createStepWrite(engine: EngineSettingsStore, onEnding: (isEnding: boolean) => void) {
  const [isBusy, setIsBusy] = createSignal(false);
  const [error, setError] = createSignal<string>();
  const [retry, setRetry] = createSignal<() => Promise<void>>();
  /** One call, so a refusal leaves nothing half applied; `true` when the engine took the changes or there were none. The last refusal is gone while the write is under way, so the same reason twice is shown twice. */
  const write = async (changes: SettingsPatchParams): Promise<boolean> => {
    setError(undefined);
    if (Object.keys(changes).length === 0) {
      return true;
    }
    setIsBusy(true);
    const reason = await engine.patch(changes);
    setIsBusy(false);
    setError(reason);
    return reason === undefined;
  };
  /** Writes `patch` and calls `onDone` when the engine took it; a write that `isEnding` the flow says so while it is under way. */
  const attempt = async (patch: SettingsPatchParams, isEnding: boolean, onDone: () => void): Promise<void> => {
    if (isBusy()) {
      return;
    }
    setRetry(() => () => attempt(patch, isEnding, onDone));
    onEnding(isEnding);
    if (await write(patch)) {
      return onDone();
    }
    onEnding(false);
  };
  return { isBusy, error, attempt, clearError: () => setError(undefined), tryAgain: () => retry()?.() };
}
