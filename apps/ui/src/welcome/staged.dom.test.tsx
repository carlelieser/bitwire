import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { createEngineSettings } from "../settings/engine";
import { settleReads } from "../testing/user";
import { createStagedSettings } from "./staged";

async function start() {
  const engine = new FakeEngine(SCENARIOS.welcome, 1_800_000_000);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await settleReads();
  return { engine, staged: createRoot(() => createStagedSettings(settings)) };
}

describe("the settings a welcome step holds", () => {
  it("holds a change made by either write path, and shows it over the engine's value", async () => {
    const { engine, staged } = await start();

    await staged.store.patch({ "storage.sort_by_category": true });
    await staged.store.tryPatch({ "storage.default_dir": "/Users/preview/Other" });

    expect(staged.pending()).toEqual({ "storage.sort_by_category": true, "storage.default_dir": "/Users/preview/Other" });
    expect(staged.store.view()?.["storage.default_dir"]).toBe("/Users/preview/Other");
    expect((await engine.settingsGet())["storage.sort_by_category"]).toBe(false);
  });

  it("refuses a reset, which cannot wait", async () => {
    const { staged } = await start();

    await expect(staged.store.reset()).rejects.toThrow("cannot reset");
  });

  it("drops what is held for one setting, or for all", async () => {
    const { staged } = await start();
    await staged.store.patch({ "storage.sort_by_category": true, "storage.default_dir": "/Users/preview/Other" });

    staged.unstage("storage.default_dir");
    expect(staged.pending()).toEqual({ "storage.sort_by_category": true });
    staged.discard();

    expect(staged.pending()).toEqual({});
  });

  it("keeps what fixes a setting", async () => {
    const engine = new FakeEngine(SCENARIOS["welcome-policy"], 1_800_000_000);
    const transport = new FakeTransport(engine, { kind: "up" });
    await transport.connect();
    const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
    await settleReads();

    const staged = createRoot(() => createStagedSettings(settings));

    expect(staged.store.fixedBy("storage.default_dir")).toBe("Set by your organization's policy.");
    expect(staged.store.isEditable("storage.default_dir")).toBe(false);
  });
});
