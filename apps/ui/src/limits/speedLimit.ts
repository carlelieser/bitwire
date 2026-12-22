// The engine's download limit as the main window shows and changes it: read
// from `limits.download` and `limits.presets`, changed with `engine.setLimits`
// (FEATURES F-2.4).

import type { Accessor } from "solid-js";

import type { EngineApi, EngineSetLimitsParams, SettingsView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { createEngineSettings } from "../settings/engine";
import { parseRate } from "./rate";

export interface SpeedLimit {
  /** Bytes per second, `null` for none; `undefined` until the engine's settings are known. */
  current: () => number | null | undefined;
  /** Bytes per second, slowest first, as the engine keeps them. */
  presets: () => number[];
  /** Rejects with the engine's refusal, or the link's failure. */
  set: (bytesPerSecond: number | null) => Promise<void>;
}

/** No limit is the call without a rate. */
export function limitParams(bytesPerSecond: number | null): EngineSetLimitsParams {
  return bytesPerSecond === null ? {} : { download: bytesPerSecond };
}

export function speedLimitOf(view: Accessor<SettingsView | undefined>, api: Pick<EngineApi, "engineSetLimits">): SpeedLimit {
  return {
    current: () => {
      const settings = view();
      return settings === undefined ? undefined : parseRate(settings["limits.download"] ?? "off");
    },
    presets: () => (view()?.["limits.presets"] ?? []).flatMap((text) => parseRate(text) ?? []),
    set: async (bytesPerSecond) => void (await api.engineSetLimits(limitParams(bytesPerSecond))),
  };
}

/** Follows the engine's settings while connected. */
export function createSpeedLimit(api: EngineApi, transport: EngineTransport, isConnected: Accessor<boolean>): SpeedLimit {
  return speedLimitOf(createEngineSettings(api, transport, isConnected).view, api);
}
