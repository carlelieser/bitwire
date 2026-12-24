import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

describe("plugins in the fake engine", () => {
  it("lists none, and offers installing from a file while plugins.allow_sideload is on", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);

    const before = await engine.pluginList();
    await engine.settingsPatch({ "plugins.allow_sideload": false });
    const after = await engine.pluginList();

    expect(before).toEqual({ plugins: [], canSideload: true });
    expect(after.canSideload).toBe(false);
  });

  it("refuses a plugin it does not have as not found, naming it", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);

    const refusal = await engine.pluginEnable({ id: "dev.example.releases" }).catch((error: unknown) => error);

    expect(refusal).toBeInstanceOf(EngineError);
    expect((refusal as EngineError).code).toBe(1101);
    expect((refusal as EngineError).data).toMatchObject({ kind: "not_found", pluginId: "dev.example.releases" });
  });
});
