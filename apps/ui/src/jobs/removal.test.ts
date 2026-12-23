import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { planRemoval, removalDialog, removalRequests, removalToast } from "./removal";
import type { Row } from "./table";

function row(id: string, state: JobState, completedBytes = 0, fileReplaced = false): Row {
  return { job: { id, name: `${id}.zip`, state, completedBytes, ...(fileReplaced ? { fileReplaced } : {}) } as JobView, speed: 0, connections: 0, revision: 0 };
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
  it("names how many of the jobs match the list and how many it shows marked as no longer matching", () => {
    const isOutside = (id: string) => id.startsWith("x");
    const some = removalDialog(planRemoval([row("a", "complete"), row("x1", "complete"), row("x2", "active")], isOutside), 1000);
    const one = removalDialog(planRemoval([row("x1", "complete")], isOutside), 1000);
    const none = removalDialog(planRemoval([row("a", "complete")], isOutside), 1000);

    expect(some.body).toBe("1 isn't finished and will be cancelled. 1 matches this list and 2 do not.");
    expect(one.body).toBe("The file stays on disk unless you choose otherwise. It no longer matches this list.");
    expect(none.body).toBe("The file stays on disk unless you choose otherwise.");
  });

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
    expect(mixed.body).toBe("2 aren't finished and will be cancelled.");
    expect(mixed.checks.map((check) => [check.id, check.isOn])).toEqual([
      ["data", true],
      ["trash", false],
    ]);
  });
});

describe("removalDialog's words", () => {
  it("counts every job not finished, paused, queued, and failed ones among them, as not finished rather than downloading", () => {
    const mixed = labels([row("a", "complete"), row("b", "paused"), row("c", "failed"), row("d", "queued")]);

    expect(mixed.body).toBe("3 aren't finished and will be cancelled.");
  });

  it("groups the digits of every count as the system writes numbers", () => {
    const many = (count: number, state: JobState) => Array.from({ length: count }, (_, at) => row(`${state}${at}`, state));
    const isOutside = (id: string) => id.startsWith("complete");
    const mixed = removalDialog(planRemoval([...many(1_500, "complete"), ...many(2_000, "paused")], isOutside), 1000);
    const cancelled = labels(many(1_200, "paused"));
    const grouped = (count: number) => new Intl.NumberFormat().format(count);

    expect(mixed.title).toBe(`Remove ${grouped(3_500)} downloads?`);
    expect(mixed.body).toBe(`${grouped(2_000)} aren't finished and will be cancelled. ${grouped(2_000)} match this list and ${grouped(1_500)} do not.`);
    expect(cancelled.title).toBe(`Cancel ${grouped(1_200)} downloads?`);
    expect(grouped(1_500)).not.toBe("1500");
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
    expect(removalToast(3, 0)).toBe("Removed 3 downloads.");
    expect(removalToast(3, 3)).toBe("Moved 3 files to the Trash.");
    expect(removalToast(1, 0)).toBe("Removed 1 download.");
    expect(removalToast(1, 1)).toBe("Moved 1 file to the Trash.");
    expect(removalToast(3, 2)).toBe("Removed 3 downloads. Moved 2 files to the Trash.");
  });

  it("says nothing when nothing was removed", () => {
    expect(removalToast(0, 0)).toBeUndefined();
  });
});

describe("removalDialog for files another download replaced", () => {
  it("offers no Trash for finished jobs that were all replaced, and says why", () => {
    const one = labels([row("a", "complete", 0, true)]);
    const many = labels([row("a", "complete", 0, true), row("b", "complete", 0, true)]);

    expect(one.checks).toEqual([]);
    expect(one.body).toBe("The file stays on disk unless you choose otherwise. Another download replaced this file, so it is left alone.");
    expect(many.checks).toEqual([]);
    expect(many.body).toContain("Other downloads replaced these files, so they are left alone.");
  });

  it("says how many files the Trash applies to when only some were replaced", () => {
    const some = labels([row("a", "complete"), row("b", "complete", 0, true), row("c", "complete")]);

    expect(some.checks).toEqual([{ id: "trash", label: "Move 2 of 3 files to the Trash", isOn: false }]);
    expect(some.body).toContain("1 of them were replaced by other downloads and are left alone.");
  });

  it("keeps the cancel check and drops the Trash in a mixed removal of only replaced files", () => {
    const mixed = labels([row("a", "complete", 0, true), row("b", "active")]);

    expect(mixed.checks.map((check) => check.id)).toEqual(["data"]);
  });
});
