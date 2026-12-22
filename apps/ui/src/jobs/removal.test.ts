import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { planRemoval, removalDialog, removalRequests, removalToast } from "./removal";
import type { Row } from "./table";

function row(id: string, state: JobState, completedBytes = 0): Row {
  return { job: { id, name: `${id}.zip`, state, completedBytes } as JobView, speed: 0, connections: 0, revision: 0 };
}

const labels = (rows: Row[], base: 1000 | 1024 = 1000) => removalDialog(planRemoval(rows), base);

describe("planRemoval", () => {
  it("splits complete jobs from the rest", () => {
    const plan = planRemoval([row("a", "complete"), row("b", "active"), row("c", "failed")]);

    expect(plan.finished.map((one) => one.job.id)).toEqual(["a"]);
    expect(plan.unfinished.map((one) => one.job.id)).toEqual(["b", "c"]);
  });
});

describe("removalDialog", () => {
  it("asks to cancel unfinished jobs, with the data on by default", () => {
    const one = labels([row("a", "active", 2_000_000)]);
    const many = labels([row("a", "active", 1_000_000), row("b", "paused", 1_000_000)]);

    expect(one).toEqual({
      title: "Cancel a.zip?",
      body: "2.0 MB downloaded so far.",
      keep: "Keep downloading",
      confirm: "Cancel download",
      checks: [{ id: "data", label: "Delete downloaded data", isOn: true }],
    });
    expect(many.title).toBe("Cancel 2 downloads?");
    expect(many.body).toBe("2.0 MB downloaded so far.");
  });

  it("asks to remove finished jobs, with the Trash off by default", () => {
    const one = labels([row("a", "complete")]);

    expect(one).toEqual({
      title: "Remove a.zip from the list?",
      body: "The file stays on disk unless you choose otherwise.",
      keep: "Keep",
      confirm: "Remove",
      checks: [{ id: "trash", label: "Move the file to the Trash", isOn: false }],
    });
    expect(labels([row("a", "complete"), row("b", "complete")]).title).toBe("Remove 2 downloads from the list?");
  });

  it("says how many are cancelled when finished and unfinished jobs are mixed", () => {
    const mixed = labels([row("a", "complete"), row("b", "active"), row("c", "queued")]);

    expect(mixed.title).toBe("Remove 3 downloads?");
    expect(mixed.body).toBe("2 are still downloading and will be cancelled.");
    expect(mixed.checks.map((check) => [check.id, check.isOn])).toEqual([
      ["data", true],
      ["trash", false],
    ]);
  });
});

describe("removalRequests", () => {
  const mixed = planRemoval([row("a", "complete"), row("b", "active")]);

  it("sends each kind with its own choice", () => {
    expect(removalRequests(mixed, new Set(["data"]))).toEqual([
      { isFinished: false, params: { ids: ["b"], deleteData: true } },
      { isFinished: true, params: { ids: ["a"], deleteData: false } },
    ]);
    expect(removalRequests(mixed, new Set(["trash"]))).toEqual([
      { isFinished: false, params: { ids: ["b"], deleteData: false } },
      { isFinished: true, params: { ids: ["a"], deleteData: true } },
    ]);
  });

  it("sends nothing for a kind with no jobs", () => {
    expect(removalRequests(planRemoval([row("a", "complete")]), new Set())).toEqual([{ isFinished: true, params: { ids: ["a"], deleteData: false } }]);
  });
});

describe("removalToast", () => {
  it("tells how many downloads left the list, or how many files went to the Trash", () => {
    expect(removalToast(3, false)).toBe("Removed 3 downloads.");
    expect(removalToast(3, true)).toBe("Moved 3 files to the Trash.");
    expect(removalToast(1, false)).toBe("Removed 1 download.");
    expect(removalToast(1, true)).toBe("Moved 1 file to the Trash.");
  });

  it("says nothing when nothing was removed", () => {
    expect(removalToast(0, false)).toBeUndefined();
  });
});
