// The engine's settings in the settings window: read once connected, kept
// current from `settings.changed`, and changed one key at a time.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import { reasonOf } from "../engine/errors";
import { limitRefusal } from "../limits/refusal";
import type { EngineApi, SettingSource, SettingsChangedEvent, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

export type SettingsKey = Exclude<keyof SettingsView, "sources">;

/** Where a value fixed by the environment, a flag, or the managed policy comes from, in words; `undefined` when a change can still take effect. */
export function fixedBy(source: SettingSource | undefined): string | undefined {
  switch (source?.layer) {
    case "environment":
      return `Set by the ${source.origin} variable.`;
    case "flag":
      return "Set by the --set flag the engine started with.";
    case "policy":
      return "Set by your organization's policy.";
    default:
      return undefined;
  }
}

/** Why the engine refused, or `undefined` when it did as asked. */
export type Outcome = Promise<string | undefined>;

export function createEngineSettings(api: EngineApi, transport: EngineTransport, isConnected: Accessor<boolean>) {
  const [view, setView] = createSignal<SettingsView>();
  const [failure, setFailure] = createSignal<string>();
  const load = () => {
    api.settingsGet().then(
      (settings) => (setView(settings), setFailure(undefined)),
      (error: unknown) => setFailure(reasonOf(error)),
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
      return limitRefusal(error) ?? reasonOf(error);
    }
  };
  const isReady = () => isConnected() && view() !== undefined;
  return {
    view,
    failure,
    /** Whether the settings can be changed now. */
    isReady,
    /** Why `key` cannot be changed, when a variable, a flag, or the policy sets it. */
    fixedBy: (key: SettingsKey) => fixedBy(view()?.sources?.[key]),
    /** Whether the managed policy locks `key`, which a reset by name is refused for too. */
    isPolicyLocked: (key: SettingsKey) => view()?.sources?.[key]?.layer === "policy",
    /** Whether `key` can be changed now. */
    isEditable: (key: SettingsKey) => isReady() && fixedBy(view()?.sources?.[key]) === undefined,
    patch: (changes: SettingsPatchParams) => change(api.settingsPatch(changes)),
    /** Every setting when no keys are given. */
    reset,
    /** Grows with each reset, so fields drop what was typed in them. */
    resets,
  };
}

export type EngineSettingsStore = ReturnType<typeof createEngineSettings>;
