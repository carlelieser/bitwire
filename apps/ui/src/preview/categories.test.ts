import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

describe("categories in the fake engine", () => {
  it("sorts a new job by its name unless one is given, the entry's before the shared one", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);
    const inputs = ["https://example.com/film.mkv", { input: "https://example.com/book.epub", category: "archives" }, "https://example.com/README"];

    const added = await engine.jobAdd({ inputs: inputs.slice(0, 1) });
    const shared = await engine.jobAdd({ inputs: inputs.slice(1), options: { category: "audio" } });

    expect(added.jobs.map((job) => [job.category, job.isCategoryChosen])).toEqual([["video", false]]);
    expect(shared.jobs.map((job) => [job.category, job.isCategoryChosen])).toEqual([
      ["archives", true],
      ["audio", true],
    ]);
  });

  it("sets a category by hand, hands it back with null, and lists by it", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);
    const [job] = (await engine.jobAdd({ inputs: ["https://example.com/film.mkv", "https://example.com/song.flac"] })).jobs;
    const id = job?.id ?? "";

    const chosen = await engine.jobUpdate({ id, category: "documents" });
    const listed = await engine.jobList({ category: "documents" });
    const handedBack = await engine.jobUpdate({ id, category: null });

    expect([chosen.category, chosen.isCategoryChosen]).toEqual(["documents", true]);
    expect(listed.jobs.map((entry) => entry.id)).toEqual([id]);
    expect([handedBack.category, handedBack.isCategoryChosen]).toEqual(["video", false]);
  });
});
