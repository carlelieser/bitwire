// The writes of the welcome flow: one call to the engine each, with whether it
// is under way, why the engine refused it, and trying the write again.

import { createSignal } from "solid-js";

import { isOutcomeUnknown } from "../engine/errors";
import type { SettingsPatchParams } from "../engine/rpc.gen";
import { describeSetupRefusal, type EngineSettingsStore } from "../settings/engine";

/** A refusal is an object of its own, so the same reason twice is two refusals, each announced. */
export interface Refusal {
  text: string;
  /** The connection closed before the engine answered: the write may or may not have been made (P-122, P3). */
  isOutcomeUnknown: boolean;
}

/** Why the engine refused the last write: in an alert, or, when it is the folder's, under the folder's field. */
function createRefusals() {
  const [error, setError] = createSignal<Refusal>();
  const [fieldRefusal, setFieldRefusal] = createSignal<Refusal>();
  return {
    error,
    /** The refusal that is about the folder field, which the field shows and no alert repeats. */
    fieldRefusal,
    /** A refusal stays shown while the write is tried again, and is replaced by the next one. */
    show: (failure: unknown, changes: SettingsPatchParams) => {
      const { text, isFolder } = describeSetupRefusal(failure, changes);
      const refusal = { text, isOutcomeUnknown: isOutcomeUnknown(failure) };
      setError(isFolder ? undefined : refusal);
      setFieldRefusal(isFolder ? refusal : undefined);
    },
    clearError: () => setError(undefined),
    clearFieldRefusal: () => setFieldRefusal(undefined),
  };
}

type Refusals = ReturnType<typeof createRefusals>;

/** One call, so a refusal leaves nothing half applied; `true` when the engine took the changes or there were none. */
async function write(engine: EngineSettingsStore, refusals: Refusals, setIsBusy: (isBusy: boolean) => void, changes: SettingsPatchParams): Promise<boolean> {
  refusals.clearFieldRefusal();
  const failure = Object.keys(changes).length === 0 ? undefined : await busyWhile(setIsBusy, () => engine.tryPatch(changes));
  if (failure === undefined) {
    refusals.clearError();
    return true;
  }
  refusals.show(failure, changes);
  return false;
}

async function busyWhile<Result>(setIsBusy: (isBusy: boolean) => void, call: () => Promise<Result>): Promise<Result> {
  setIsBusy(true);
  try {
    return await call();
  } finally {
    setIsBusy(false);
  }
}

export function createStepWrite(engine: EngineSettingsStore, onEnding: (isEnding: boolean) => void) {
  const [isBusy, setIsBusy] = createSignal(false);
  const [retry, setRetry] = createSignal<() => Promise<void>>();
  const refusals = createRefusals();
  /** Writes what `patch` gives and calls `onDone` when the engine took it; a write that `isEnding` the flow says so while it is under way. The patch is read again by each try, so a retry sends what the step holds then. */
  const attempt = async (patch: () => SettingsPatchParams, isEnding: boolean, onDone: () => void): Promise<void> => {
    if (isBusy()) {
      return;
    }
    setRetry(() => () => attempt(patch, isEnding, onDone));
    onEnding(isEnding);
    if (await write(engine, refusals, setIsBusy, patch())) {
      return onDone();
    }
    onEnding(false);
  };
  return {
    isBusy,
    error: refusals.error,
    fieldRefusal: refusals.fieldRefusal,
    attempt,
    clearError: () => (refusals.clearError(), refusals.clearFieldRefusal()),
    clearFieldRefusal: refusals.clearFieldRefusal,
    tryAgain: () => retry()?.(),
  };
}
