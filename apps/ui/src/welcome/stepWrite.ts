// One write of a step's choices to the engine, with whether it is under way
// and why the engine refused it.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineSettingsStore } from "../settings/engine";

export function createStepWrite(engine: EngineSettingsStore) {
  const [isBusy, setIsBusy] = createSignal(false);
  const [error, setError] = createSignal<string>();
  /** Writes `changes` in one call, so a refusal leaves nothing half applied; `true` when the engine took them or there were none. */
  const write = async (changes: SettingsPatchParams): Promise<boolean> => {
    if (Object.keys(changes).length === 0) {
      return true;
    }
    setIsBusy(true);
    const reason = await engine.patch(changes);
    setIsBusy(false);
    setError(reason);
    return reason === undefined;
  };
  return { isBusy, error, write, clearError: () => setError(undefined) };
}
