import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

describe("the fake engine's allowed values", () => {
  const engine = () => new FakeEngine(SCENARIOS.all, NOW);

  it("refuses a value outside its setting's range or choices with what the setting allows", async () => {
    await expect(engine().settingsPatch({ "connections.per_job": 99 })).rejects.toMatchObject({
      message: "connections.per_job must be a whole number from 1 to 32",
      data: { kind: "invalid_input", path: "connections.per_job", allowed: { name: "wholeNumber", min: 1, max: 32 } },
    });
    await expect(engine().settingsPatch({ "connections.min_segment": "1KiB" })).rejects.toMatchObject({
      message: "connections.min_segment must be a size from 256KiB to 16MiB",
      data: { allowed: { name: "size", min: 262_144, max: 16_777_216 } },
    });
    await expect(engine().settingsPatch({ "retry.base": "2h" })).rejects.toMatchObject({
      message: "retry.base must be a duration from 100ms to 1h",
      data: { allowed: { name: "duration", min: 100, max: 3_600_000 } },
    });
    const choice = { "resume.on_remote_change": "ask" } as unknown as { "resume.on_remote_change": "fail" };
    await expect(engine().settingsPatch(choice)).rejects.toMatchObject({
      message: "resume.on_remote_change must be one of restart, fail, trust",
      data: { allowed: { name: "oneOf", values: ["restart", "fail", "trust"] } },
    });
  });

  it("takes a value inside what its setting allows", async () => {
    const view = await engine().settingsPatch({ "connections.per_job": 32, "retry.base": "1h", "connections.min_segment": "16MiB" });

    expect([view["connections.per_job"], view["retry.base"], view["connections.min_segment"]]).toEqual([32, "1h", "16MiB"]);
  });
});
