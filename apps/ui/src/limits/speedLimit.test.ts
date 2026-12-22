import { describe, expect, it } from "vitest";

import type { EngineSetLimitsParams, SettingsView } from "../engine/rpc.gen";
import { limitOfEvent, limitParams, speedLimitOf } from "./speedLimit";

const view = (changes: Partial<SettingsView>) => ({ "limits.presets": ["1MB", "5MB", "10MB"], ...changes }) as SettingsView;

function limitOf(settings: SettingsView | undefined, reported?: number | null) {
  const sent: EngineSetLimitsParams[] = [];
  const limit = speedLimitOf(() => settings, () => reported, {
    engineSetLimits: async (params = {}) => (sent.push(params), {}),
  });
  return { limit, sent };
}

describe("speedLimitOf", () => {
  it("is unknown until the settings are", () => {
    expect(limitOf(undefined).limit.current()).toBeUndefined();
    expect(limitOf(undefined).limit.presets()).toEqual([]);
  });

  it("reads the limit in effect and the presets as the engine writes them", () => {
    const { limit } = limitOf(view({ "limits.download": "3MB", "limits.presets": ["512KiB", "2MB"] }));

    expect([limit.current(), limit.presets()]).toEqual([3_000_000, [524_288, 2_000_000]]);
  });

  it("reads a missing limit as none", () => {
    expect(limitOf(view({})).limit.current()).toBeNull();
  });

  it("takes the limit an engine.limits event reported over the settings", () => {
    const settings = view({ "limits.download": "3MB" });

    expect(limitOf(settings, 7_000_000).limit.current()).toBe(7_000_000);
    expect(limitOf(settings, null).limit.current()).toBeNull();
    expect(limitOf(undefined, 7_000_000).limit.current()).toBe(7_000_000);
  });

  it("asks the engine for a rate, or for none", async () => {
    const { limit, sent } = limitOf(view({}));

    await limit.set(5_000_000);
    await limit.set(null);

    expect(sent).toEqual([{ download: 5_000_000 }, { download: null }]);
    expect(limitParams(null)).toEqual({ download: null });
  });
});

describe("limitOfEvent", () => {
  it("reads an absent limit as none", () => {
    expect([limitOfEvent({ seq: 1 }), limitOfEvent({ seq: 2, download: 3_000_000 })]).toEqual([null, 3_000_000]);
  });
});
