// The writes of the welcome flow: one call to the engine each, with whether it
// is under way, why the engine refused it, and trying the write again.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import { describeRefusal, type EngineSettingsStore } from "../settings/engine";

/** A refusal is an object of its own, so the same reason twice is two refusals, each announced. */
export interface Refusal {
  text: string;
}

export function createStepWrite(engine: EngineSettingsStore, onEnding: (isEnding: boolean) => void) {
  const [isBusy, setIsBusy] = createSignal(false);
  const [error, setError] = createSignal<Refusal>();
  const [fieldRefusal, setFieldRefusal] = createSignal<Refusal>();
  const [retry, setRetry] = createSignal<() => Promise<void>>();
  /** One call, so a refusal leaves nothing half applied; `true` when the engine took the changes or there were none. A refusal stays shown while the write is tried again, and is replaced by the next one. */
  const write = async (changes: SettingsPatchParams): Promise<boolean> => {
    setFieldRefusal(undefined);
    if (Object.keys(changes).length === 0) {
      setError(undefined);
      return true;
    }
    setIsBusy(true);
    const failure = await engine.tryPatch(changes);
    setIsBusy(false);
    if (failure === undefined) {
      setError(undefined);
      return true;
    }
    const { text, isFolder } = describeRefusal(failure, changes);
    setError(isFolder ? undefined : { text });
    setFieldRefusal(isFolder ? { text } : undefined);
    return false;
  };
  /** Writes what `patch` gives and calls `onDone` when the engine took it; a write that `isEnding` the flow says so while it is under way. The patch is read again by each try, so a retry sends what the step holds then. */
  const attempt = async (patch: () => SettingsPatchParams, isEnding: boolean, onDone: () => void): Promise<void> => {
    if (isBusy()) {
      return;
    }
    setRetry(() => () => attempt(patch, isEnding, onDone));
    onEnding(isEnding);
    if (await write(patch())) {
      return onDone();
    }
    onEnding(false);
  };
  return {
    isBusy,
    error,
    /** The refusal that is about the folder field, which the field shows and no alert repeats. */
    fieldRefusal,
    attempt,
    clearError: () => (setError(undefined), setFieldRefusal(undefined)),
    clearFieldRefusal: () => setFieldRefusal(undefined),
    tryAgain: () => retry()?.(),
  };
}
