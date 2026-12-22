import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { entryIds, finishedIds, isAvailable, menuGroups, openableIds, openOnEnter, type QueueChoice, queueTargets } from "./actions";
import type { Row } from "./table";

function row(id: string, state: JobState, queue = "q1"): Row {
  return { job: { id, state, queue } as JobView, speed: 0, connections: 0, revision: 0 };
}

describe("finishedIds", () => {
  it("keeps only finished jobs", () => {
    expect(finishedIds([row("a", "complete"), row("b", "active"), row("c", "failed"), row("d", "complete")])).toEqual(["a", "d"]);
  });
});

function replaced(id: string): Row {
  const finished = row(id, "complete");
  return { ...finished, job: { ...finished.job, fileReplaced: true } };
}

describe("a finished job whose file another download replaced", () => {
  it("is finished, but not openable", () => {
    expect(finishedIds([replaced("a"), row("b", "complete")])).toEqual(["a", "b"]);
    expect(openableIds([replaced("a"), row("b", "complete")])).toEqual(["b"]);
  });

  it("is not opened by Enter, which goes to the details instead", () => {
    expect(openOnEnter([replaced("a")])).toEqual([]);
    expect(openOnEnter([replaced("a"), row("b", "complete")])).toEqual([]);
  });

  it("lists Copy URL, Edit and Remove, and leaves out Open and Reveal", () => {
    expect(menuGroups([replaced("a")]).map((group) => group.map((entry) => entry.action))).toEqual([["copy"], ["edit"], ["remove"]]);
    expect(menuGroups([replaced("a"), row("b", "complete")])[0]?.map((entry) => [entry.action, entry.ids])).toEqual([["open", ["b"]], ["reveal", ["b"]], ["copy", ["a", "b"]]]);
  });
});

describe("openOnEnter", () => {
  it("opens the file of a finished job", () => {
    expect(openOnEnter([row("a", "complete")])).toEqual(["a"]);
  });

  it("leaves unfinished and mixed selections to the details pane", () => {
    expect(openOnEnter([row("a", "active")])).toEqual([]);
    expect(openOnEnter([row("a", "complete"), row("b", "paused")])).toEqual([]);
    expect(openOnEnter([])).toEqual([]);
  });
});

describe("menuGroups", () => {
  const listing = (rows: Row[]) => menuGroups(rows).map((group) => group.map((entry) => entry.action));

  it("lists Open, Reveal, Edit and Remove for a finished job", () => {
    expect(listing([row("a", "complete")])).toEqual([["open", "reveal", "copy"], ["edit"], ["remove"]]);
  });

  it("lists what fits each unfinished state, with Cancel last", () => {
    expect(listing([row("a", "active")])).toEqual([["pause"], ["copy"], ["moveTop", "moveBottom"], ["edit"], ["cancel"]]);
    expect(listing([row("a", "paused")])).toEqual([["resume"], ["copy"], ["moveTop", "moveBottom"], ["edit"], ["cancel"]]);
    expect(listing([row("a", "failed")])).toEqual([["retry", "restart"], ["copy"], ["moveTop", "moveBottom"], ["edit"], ["cancel"]]);
  });

  it("hides actions that apply to none of the jobs and acts on those that apply only", () => {
    const groups = menuGroups([row("a", "complete"), row("b", "active"), row("c", "complete")]);
    const idsOf = (action: string) => groups.flat().find((entry) => entry.action === action)?.ids;

    expect(groups.flat().map((entry) => entry.action)).toEqual(["pause", "open", "reveal", "copy", "moveTop", "moveBottom", "edit", "cancel", "remove"]);
    expect(idsOf("open")).toEqual(["a", "c"]);
    expect(idsOf("cancel")).toEqual(["b"]);
    expect(idsOf("remove")).toEqual(["a", "c"]);
  });

  it("lists nothing for no jobs", () => {
    expect(menuGroups([])).toEqual([]);
  });
});

describe("entryIds", () => {
  const queues: QueueChoice[] = [
    { id: "q1", name: "Main" },
    { id: "q2", name: "Night" },
  ];
  const groups = menuGroups([row("a", "active", "q1"), row("b", "paused", "q2"), row("c", "complete")], false, queues);

  it("gives the jobs an item acts on, among the rows given", () => {
    expect(entryIds(groups, { action: "pause" })).toEqual(["a"]);
    expect(entryIds(groups, { action: "copy" })).toEqual(["a", "b", "c"]);
  });

  it("gives Move to queue the jobs not in the queue chosen, and nothing for a queue none can move to", () => {
    expect(entryIds(groups, { action: "moveToQueue", queue: "q2" })).toEqual(["a"]);
    expect(entryIds(groups, { action: "moveToQueue", queue: "gone" })).toEqual([]);
  });

  it("gives nothing for an item the rows given do not list", () => {
    expect(entryIds(groups, { action: "retry" })).toEqual([]);
  });
});

describe("isAvailable", () => {
  it("allows every action while the engine is connected", () => {
    for (const action of ["pause", "resume", "retry", "restart", "cancel", "remove", "open", "reveal", "copy", "edit", "moveTop", "moveBottom", "moveToQueue"] as const) {
      expect(isAvailable(action, false)).toBe(true);
    }
  });

  it("leaves only the file and clipboard actions while the list is dimmed", () => {
    for (const action of ["open", "reveal", "copy"] as const) {
      expect(isAvailable(action, true)).toBe(true);
    }
    for (const action of ["pause", "resume", "retry", "restart", "cancel", "remove", "edit", "moveTop", "moveBottom", "moveToQueue"] as const) {
      expect(isAvailable(action, true)).toBe(false);
    }
  });
});

describe("menuGroups while dimmed", () => {
  const listing = (rows: Row[]) => menuGroups(rows, true, queues).map((group) => group.map((entry) => entry.action));

  it("keeps Open, Reveal and Copy URL and drops the engine entries", () => {
    expect(listing([row("a", "complete")])).toEqual([["open", "reveal", "copy"]]);
    expect(listing([row("a", "complete"), row("b", "active")])).toEqual([["open", "reveal", "copy"]]);
  });

  it("lists only Copy URL for unfinished jobs", () => {
    expect(listing([row("a", "failed")])).toEqual([["copy"]]);
  });
});

const queues: QueueChoice[] = [
  { id: "q1", name: "Default" },
  { id: "q2", name: "Night" },
];

describe("Copy URL", () => {
  const copyIds = (rows: Row[]) => menuGroups(rows).flat().find((entry) => entry.action === "copy")?.ids;

  it("applies to every selected job, finished or not", () => {
    expect(copyIds([row("a", "complete"), row("b", "failed"), row("c", "active")])).toEqual(["a", "b", "c"]);
  });
});

describe("Edit…", () => {
  const editIds = (rows: Row[]) => menuGroups(rows).flat().find((entry) => entry.action === "edit")?.ids;

  it("applies to the unfinished jobs only", () => {
    expect(editIds([row("a", "complete"), row("b", "paused"), row("c", "waiting")])).toEqual(["b", "c"]);
  });

  it("opens a lone finished job, for its category", () => {
    expect(editIds([row("a", "complete")])).toEqual(["a"]);
  });

  it("is hidden when several jobs are all finished", () => {
    expect(editIds([row("a", "complete"), row("b", "complete")])).toBeUndefined();
  });
});

describe("Move to top and Move to bottom", () => {
  const entries = (rows: Row[]) => menuGroups(rows, false, queues).flat();

  it("act on the unfinished jobs only", () => {
    const found = entries([row("a", "complete"), row("b", "queued"), row("c", "failed")]);

    expect(found.find((entry) => entry.action === "moveTop")?.ids).toEqual(["b", "c"]);
    expect(found.find((entry) => entry.action === "moveBottom")?.ids).toEqual(["b", "c"]);
  });

  it("are hidden for finished jobs", () => {
    const actions = entries([row("a", "complete")]).map((entry) => entry.action);

    expect(actions).not.toContain("moveTop");
    expect(actions).not.toContain("moveBottom");
    expect(actions).not.toContain("moveToQueue");
  });
});

describe("Move to queue", () => {
  it("lists each queue with the unfinished jobs not in it", () => {
    const rows = [row("a", "active", "q1"), row("b", "paused", "q2"), row("c", "complete", "q1")];

    expect(queueTargets(rows, queues)).toEqual([
      { id: "q1", name: "Default", ids: ["b"] },
      { id: "q2", name: "Night", ids: ["a"] },
    ]);
  });

  it("leaves out a queue that holds every selected job", () => {
    expect(queueTargets([row("a", "active", "q1")], queues)).toEqual([{ id: "q2", name: "Night", ids: ["a"] }]);
  });

  it("is hidden when no other queue exists or no queues are known", () => {
    const listed = (found: QueueChoice[]) => menuGroups([row("a", "active", "q1")], false, found).flat().some((entry) => entry.action === "moveToQueue");

    expect(listed([{ id: "q1", name: "Default" }])).toBe(false);
    expect(listed([])).toBe(false);
    expect(listed(queues)).toBe(true);
  });

  it("follows the spec's group order", () => {
    const groups = menuGroups([row("a", "complete"), row("b", "active")], false, queues).map((group) => group.map((entry) => entry.action));

    expect(groups).toEqual([["pause"], ["open", "reveal", "copy"], ["moveToQueue", "moveTop", "moveBottom"], ["edit"], ["cancel", "remove"]]);
  });
});
