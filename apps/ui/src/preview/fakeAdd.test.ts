import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

const links = (count: number, from = 0) => Array.from({ length: count }, (_, index) => `https://files.example/${from + index}.bin`);

describe("the fake engine's job.add bounds", () => {
  it("answers 10,000 inputs with every id, the count, and views of the first 1,000, as the engine does", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    const added = await fake.jobAdd({ inputs: links(10_000) });

    expect(added.addedCount).toBe(10_000);
    expect(added.ids).toHaveLength(10_000);
    expect(added.jobs.map((job) => job.id)).toEqual(added.ids?.slice(0, 1_000));
  });

  it("refuses more inputs than one call takes, and adds nothing", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    await expect(fake.jobAdd({ inputs: links(10_001) })).rejects.toMatchObject({ data: { kind: "invalid_params", maxRows: 10_000 } });
    expect((await fake.jobCounts()).all).toBe(0);
  });

  it("counts the skipped duplicates and lists the first 1,000", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    await fake.jobAdd({ inputs: links(1_500) });

    const again = await fake.jobAdd({ inputs: links(1_500), onDuplicate: "skip" });

    expect(again.addedCount).toBe(0);
    expect(again.skippedCount).toBe(1_500);
    expect(again.skipped).toHaveLength(1_000);
  });

  it("always sends the count of skipped duplicates, 0 included, and the list only when it has one, as the engine does", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    const added = await fake.jobAdd({ inputs: links(2) });

    expect(added.skippedCount).toBe(0);
    expect("skipped" in added).toBe(false);
  });

  it("stores the jobs of an add paused when it asks, and only then", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    const paused = await fake.jobAdd({ inputs: links(2), options: { start: "paused" } });
    const queued = await fake.jobAdd({ inputs: links(1, 2) });

    expect(paused.jobs.map((job) => [job.state, job.pausedReason])).toEqual([
      ["paused", "user"],
      ["paused", "user"],
    ]);
    expect(queued.jobs.map((job) => job.state)).toEqual(["queued"]);
  });
});
