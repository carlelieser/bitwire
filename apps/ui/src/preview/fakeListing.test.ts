import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { LISTING, firstViews } from "./fakeListing";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

const LINKS = Array.from({ length: 5 }, (_, index) => `https://example.com/files/${index}.bin`);

/** A fake engine whose answers list at most two views and three ids. */
function bounded(): FakeEngine {
  return new FakeEngine({ ...SCENARIOS.empty, listing: { ...LISTING, maxEntries: 2, maxIds: 3 } }, NOW);
}

describe("the fake engine's command answers", () => {
  it("list the first views and ids within their bounds, and count every changed job", async () => {
    const fake = bounded();
    const ids = (await fake.jobAdd({ inputs: LINKS })).jobs.map((job) => job.id);

    const answers = [await fake.jobPause({ ids }), await fake.jobResume({ ids }), await fake.enginePauseAll(), await fake.engineResumeAll()];

    for (const answer of answers) {
      expect(answer.changedCount).toBe(5);
      expect(answer.ids).toHaveLength(3);
      expect(answer.jobs.map((job) => job.id)).toEqual(answer.ids?.slice(0, 2));
    }
    expect(answers[0]?.ids).toEqual(ids.slice(0, 3));
  });

  it("list a restore's first views and ids, and count every job that came back", async () => {
    const fake = bounded();
    const ids = (await fake.jobAdd({ inputs: LINKS })).jobs.map((job) => job.id);
    const removed = await fake.jobRemove({ ids, deleteData: false });

    const restored = await fake.jobRestore({ undo: removed.undo ?? "" });

    expect(restored.restoredCount).toBe(5);
    expect(restored.ids).toEqual(ids.slice(0, 3));
    expect(restored.jobs.map((job) => job.id)).toEqual(ids.slice(0, 2));
    expect(restored.filesNotRestoredCount).toBe(0);
  });

  it("stop the views before the one that would pass the bytes, brackets and commas counted", () => {
    const views = [{ id: "a" }, { id: "b" }, { id: "c" }] as JobView[];
    const exactly = JSON.stringify(views.slice(0, 2)).length;

    expect(firstViews(views, { ...LISTING, maxBytes: exactly })).toHaveLength(2);
    expect(firstViews(views, { ...LISTING, maxBytes: exactly - 1 })).toHaveLength(1);
  });
});
