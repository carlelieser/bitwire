// The engine's settings in the settings window: read once connected, kept
// current from `settings.changed`, and changed one key at a time.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import { reason } from "../add/model";
import type { EngineApi, SettingsChangedEvent, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

export type SettingsKey = keyof SettingsView;

/** Why the engine refused, or `undefined` when it did as asked. */
export type Outcome = Promise<string | undefined>;

export function createEngineSettings(api: EngineApi, transport: EngineTransport, isConnected: Accessor<boolean>) {
  const [view, setView] = createSignal<SettingsView>();
  const [failure, setFailure] = createSignal<string>();
  const load = () => {
    api.settingsGet().then(
      (settings) => (setView(settings), setFailure(undefined)),
      (error: unknown) => setFailure(reason(error)),
    );
  };
  const receive = (notification: EngineNotification) => {
    if (notification.method === "settings.changed") {
      setView((notification.params as SettingsChangedEvent).settings);
    } else if (notification.method === "events.resync") {
      load();
    }
  };
  onCleanup(transport.listen(receive));
  createEffect(on(isConnected, (connected) => connected && load()));
  const [resets, setResets] = createSignal(0);
  const reset = async (keys?: SettingsKey[]): Outcome => {
    const refusal = await change(api.settingsReset(keys === undefined ? {} : { keys }));
    if (refusal === undefined) {
      setResets((count) => count + 1);
    }
    return refusal;
  };
  const change = async (call: Promise<SettingsView>): Outcome => {
    try {
      setView(await call);
      return undefined;
    } catch (error) {
      return reason(error);
    }
  };
  return {
    view,
    failure,
    /** Whether the settings can be changed now. */
    isReady: () => isConnected() && view() !== undefined,
    patch: (changes: SettingsPatchParams) => change(api.settingsPatch(changes)),
    /** Every setting when no keys are given. */
    reset,
    /** Grows with each reset, so fields drop what was typed in them. */
    resets,
  };
}

export type EngineSettingsStore = ReturnType<typeof createEngineSettings>;
