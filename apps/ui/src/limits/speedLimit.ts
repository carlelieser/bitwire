// The engine's download limit as the main window shows and changes it: the
// limit in effect follows `engine.limits`, the presets come from
// `limits.presets`, and a change is `engine.setLimits` (FEATURES F-2.4).
//
// `engine.limits` is the source of the limit because the engine sends it on
// every change of the limit in effect, whoever or whatever made it, as bytes
// with no text to parse. `settings.get` gives the first value, before the
// first event, and after a reconnect.

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, EngineSetLimitsParams, LimitsEvent, SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { createEngineSettings } from "../settings/engine";
import { parseRate } from "./rate";

export interface SpeedLimit {
  /** Bytes per second, `null` for none; `undefined` until the engine's limits are known. */
  current: () => number | null | undefined;
  /** Bytes per second, slowest first, as the engine keeps them. */
  presets: () => number[];
  /** Rejects with the engine's refusal, or the link's failure. */
  set: (bytesPerSecond: number | null) => Promise<void>;
}

/** No limit is `null`: an absent field leaves the limit as it is. */
export function limitParams(bytesPerSecond: number | null): EngineSetLimitsParams {
  return { download: bytesPerSecond };
}

/** What an `engine.limits` event says: absent is none. */
export const limitOfEvent = (event: LimitsEvent): number | null => event.download ?? null;

/**
 * `reported` is the limit the last `engine.limits` event gave, which is
 * newer than the settings view it is read beside.
 */
export function speedLimitOf(view: Accessor<SettingsView | undefined>, reported: Accessor<number | null | undefined>, api: Pick<EngineApi, "engineSetLimits">): SpeedLimit {
  return {
    current: () => {
      if (reported() !== undefined) {
        return reported();
      }
      const settings = view();
      return settings === undefined ? undefined : parseRate(settings["limits.download"] ?? "off");
    },
    presets: () => (view()?.["limits.presets"] ?? []).flatMap((text) => parseRate(text) ?? []),
    set: async (bytesPerSecond) => void (await api.engineSetLimits(limitParams(bytesPerSecond))),
  };
}

/** Follows the engine's limits while connected. */
export function createSpeedLimit(api: EngineApi, transport: EngineTransport, isConnected: Accessor<boolean>): SpeedLimit {
  const [reported, setReported] = createSignal<number | null>();
  const receive = (notification: EngineNotification) => {
    if (notification.method === "engine.limits") {
      setReported(limitOfEvent(notification.params as LimitsEvent));
    } else if (notification.method === "events.resync") {
      setReported(undefined);
    }
  };
  onCleanup(transport.listen(receive));
  createEffect(on(isConnected, () => setReported(undefined)));
  return speedLimitOf(createEngineSettings(api, transport, isConnected).view, reported, api);
}
