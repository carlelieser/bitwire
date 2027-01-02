import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { listed } from "./fakeAdd";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

const links = (count: number, from = 0) => Array.from({ length: count }, (_, index) => `https://files.example/${from + index}.bin`);

describe("the fake engine's job.add folder claim", () => {
  it("refuses a folder with inside-torrent in its path, naming the job whose folder holds it", async () => {
    const fake = new FakeEngine(SCENARIOS.categories, NOW);
    const [first] = (await fake.jobList({})).jobs;

    const added = fake.jobAdd({ inputs: links(1), options: { directory: "/Users/preview/inside-torrent/more" } });

    await expect(added).rejects.toMatchObject({ code: 1104, data: { kind: "invalid_input", field: "directory", path: "options.directory", jobId: first?.id } });
  });
});

describe("the fake engine's job.add keys", () => {
  it("answers a resent key as the same add and adds nothing", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const params = { inputs: [{ input: "https://files.example/a.bin", key: "0123456789abcdef0123456789abcdef" }] };

    const first = await fake.jobAdd(params);
    const again = await fake.jobAdd(params);

    expect(again.sameAdd).toEqual([{ index: 0, id: first.ids?.[0] }]);
    expect(again.addedCount).toBe(0);
    expect((await fake.jobCounts()).all).toBe(1);
  });

  it("refuses a key reused for another input", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    await fake.jobAdd({ inputs: [{ input: "https://files.example/a.bin", key: "0123456789abcdef0123456789abcdef" }] });

    await expect(fake.jobAdd({ inputs: [{ input: "https://files.example/b.bin", key: "0123456789abcdef0123456789abcdef" }] })).rejects.toMatchObject({ code: 1104, data: { kind: "invalid_input", field: "key" } });
  });
});

describe("the fake engine's job.add bounds", () => {
  it("answers with every id and the count, and lists the views that fit", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    const added = await fake.jobAdd({ inputs: links(5) });

    expect(added.addedCount).toBe(5);
    expect(added.ids).toHaveLength(5);
    expect(added.jobs.map((job) => job.id)).toEqual(added.ids);
  });

  it("lists at most so many views, in as many bytes as the engine counts, brackets and commas too", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const { jobs } = await fake.jobAdd({ inputs: links(3) });
    const [first, second] = jobs.map((job) => new TextEncoder().encode(JSON.stringify(job)).length);
    const both = 2 + (first ?? 0) + 1 + (second ?? 0);

    expect(listed(jobs, { entries: 2, bytes: Number.MAX_SAFE_INTEGER })).toHaveLength(2);
    expect(listed(jobs.slice(0, 2), { entries: 3, bytes: both })).toHaveLength(2);
    expect(listed(jobs.slice(0, 2), { entries: 3, bytes: both - 1 })).toHaveLength(1);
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
