import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { STATE_RANK } from "./fakeSort";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

describe("the fake engine's counts", () => {
  it("count every job once in All, a state, a queue, and a category, as the list totals them", async () => {
    const fake = new FakeEngine(SCENARIOS.all, NOW);

    const counts = await fake.jobCounts();

    expect(counts.all).toBe((await fake.jobList({ limit: 1 })).total);
    expect(counts.states.reduce((sum, each) => sum + each.count, 0)).toBe(counts.all);
    expect(counts.queues.reduce((sum, each) => sum + each.count, 0)).toBe(counts.all);
    expect(counts.categories.reduce((sum, each) => sum + each.count, 0)).toBe(counts.all);
    for (const { state, count } of counts.states) {
      expect((await fake.jobList({ limit: 1, states: [state] })).total).toBe(count);
    }
    for (const { id, count } of counts.queues) {
      expect((await fake.jobList({ limit: 1, queue: id })).total).toBe(count);
    }
    for (const { id, count } of counts.categories) {
      expect((await fake.jobList({ limit: 1, category: id })).total).toBe(count);
    }
  });

  it("list the states in a job's life order, and have no entry for a place without a job", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    expect(await fake.jobCounts()).toEqual({ all: 0, states: [], queues: [], categories: [] });
    await fake.jobAdd({ inputs: ["https://example.com/files/a.bin"] });
    const paused = await fake.jobAdd({ inputs: ["https://example.com/files/b.bin"] });
    await fake.jobPause({ ids: [paused.jobs[0]?.id ?? ""] });

    const counts = await fake.jobCounts();

    expect(counts.all).toBe(2);
    const ranks = counts.states.map((each) => STATE_RANK[each.state]);
    expect(ranks).toEqual([...ranks].sort((left, right) => left - right));
    expect(ranks.length).toBeGreaterThan(1);
    expect(counts.states.find((each) => each.state === "paused")?.count).toBe(1);
  });

  it("say a job moved when an update puts it in another queue or category, and not for a reorder", async () => {
    const fake = new FakeEngine(SCENARIOS.all, NOW);
    const [first, second] = (await fake.jobList({ limit: 2 })).jobs;
    const queue = (await fake.jobCounts()).queues.find((each) => each.id !== first?.queue)?.id ?? "";
    const updates: boolean[] = [];
    fake.bus.listen(({ method, params }) => {
      const { job, hasMoved } = params as { job: { id: string }; hasMoved: boolean };
      if (method === "job.updated" && job.id === first?.id) {
        updates.push(hasMoved);
      }
    });

    await fake.jobMove({ ids: [first?.id ?? ""], queue });
    await fake.jobMove({ ids: [first?.id ?? ""], queue, before: second?.id });

    expect(updates).toEqual([true, false]);
  });
});
