import { describe, expect, it } from "vitest";

import builtinTable from "../../../../api/builtin-categories.json";
import { categoryOf } from "./categories";
import { AUDIOBOOKS, FONTS, SOUNDS } from "./categoryJobs";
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

describe("the fake engine's categories", () => {
  it("has the engine's built-in table, and sorts each listed extension into its category", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);

    const builtin = (await engine.settingsGet())["categories.builtin"];

    expect(builtin).toEqual(builtinTable.map(({ id, name, extensions }) => ({ id, name, extensions })));
    for (const { id, extensions } of builtinTable) {
      for (const extension of extensions) {
        expect(categoryOf(`file.${extension.toUpperCase()}`, builtin), extension).toBe(id);
      }
    }
  });

  it("sorts by the person's categories first and hands a removed one's jobs back", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);
    await engine.settingsPatch({ "categories.user": [{ id: "isos", name: "ISOs", extensions: ["iso"] }] });

    const [job] = (await engine.jobAdd({ inputs: ["https://example.com/ubuntu.iso"] })).jobs;
    await engine.settingsPatch({ "categories.user": [] });
    const after = await engine.jobGet({ id: job?.id ?? "" });

    expect(job?.category).toBe("isos");
    expect(after.category).toBe("disk_images");
  });

  it("refuses an id that names no category where it was given", async () => {
    const engine = new FakeEngine(SCENARIOS.empty, NOW);
    const [job] = (await engine.jobAdd({ inputs: ["https://example.com/film.mkv"] })).jobs;
    const calls: [Promise<unknown>, string][] = [
      [engine.jobAdd({ inputs: ["https://example.com/a.zip"], options: { category: "films" } }), "options.category"],
      [engine.jobAdd({ inputs: ["https://example.com/a.zip", { input: "https://example.com/b.zip", category: "films" }] }), "inputs[1].category"],
      [engine.jobUpdate({ id: job?.id ?? "", category: "films" }), "category"],
      [engine.jobList({ category: "films" }), "category"],
      [engine.jobRemove({ filter: { category: "" } }), "filter.category"],
    ];

    for (const [call, path] of calls) {
      await expect(call).rejects.toMatchObject({ data: { kind: "invalid_input", field: "category", path } });
    }
    expect((await engine.jobList({})).jobs).toHaveLength(1);
  });
});

describe("the categories scenario", () => {
  it("has downloads in every built-in category, the built-in Audio renamed, and in the person's two, one of which takes its old name", async () => {
    const engine = new FakeEngine(SCENARIOS.categories, NOW);

    const settings = await engine.settingsGet();
    const listed = (await engine.jobList({})).jobs;

    expect(settings["categories.user"]).toEqual([FONTS, AUDIOBOOKS]);
    expect(settings["categories.builtin"].find((category) => category.id === "audio")?.name).toBe(SOUNDS);
    for (const id of [...builtinTable.map((category) => category.id), FONTS.id, AUDIOBOOKS.id]) {
      expect(listed.some((job) => job.category === id), id).toBe(true);
    }
  });

  it("sorts the sample downloads of the other scenarios by their names", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);

    const jobs = (await engine.jobList({})).jobs;

    expect(jobs.find((job) => job.name === "complete-example.pdf")?.category).toBe("documents");
    expect(jobs.find((job) => job.name === "failed-tls.bin")?.category).toBe("other");
  });
});
