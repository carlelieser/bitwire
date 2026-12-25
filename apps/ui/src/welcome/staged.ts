// The settings a welcome step's controls change, held until Continue or Done
// (P-75): the controls are Settings' own, and they only see a store whose
// writes wait here.

import { createSignal } from "solid-js";

import type { SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import type { EngineSettingsStore, SettingsKey } from "../settings/engine";

export function createStagedSettings(engine: EngineSettingsStore) {
  const [pending, setPending] = createSignal<SettingsPatchParams>({});
  const view = () => {
    const current = engine.view();
    return current === undefined ? undefined : ({ ...current, ...pending() } as SettingsView);
  };
  const hold = async (changes: SettingsPatchParams) => {
    setPending((held) => ({ ...held, ...changes }));
    return undefined;
  };
  const store: EngineSettingsStore = {
    ...engine,
    view,
    patch: hold,
    tryPatch: hold,
    reset: async () => {
      throw new Error("A welcome step cannot reset settings: its choices wait for Continue.");
    },
  };
  return {
    /** What the controls are given: the engine's settings with the held changes on top. */
    store,
    pending,
    /** Drops the held changes, as Skip and Back do. */
    discard: () => setPending({}),
    /** Drops what is held for one setting, so its control shows the engine's value again. */
    unstage: (key: SettingsKey) =>
      setPending((held) => {
        const { [key]: _dropped, ...rest } = held;
        return rest;
      }),
  };
}
