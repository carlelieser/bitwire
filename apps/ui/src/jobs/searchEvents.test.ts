import { describe, expect, it } from "vitest";

import { changed } from "../testing/searchModel";
import type { JobView } from "../engine/rpc.gen";
import type { Touch } from "./jobTouch";
import { isLookedAt, searchEventsOf } from "./searchEvents";

const job = { id: "j1", createdAt: 42 } as JobView;
const touch = (what: Partial<Touch>): Touch => (changed("j1", 42, what) as { touch: Touch }).touch;

describe("searchEventsOf", () => {
  it("names a job added or removed, and events lost", () => {
    expect(searchEventsOf({ method: "job.added", params: { seq: 1, job } }, [])).toEqual([{ kind: "added", createdAt: 42 }]);
    expect(searchEventsOf({ method: "job.removed", params: { seq: 2, id: "j1" } }, [])).toEqual([{ kind: "removed", id: "j1" }]);
    expect(searchEventsOf({ method: "events.resync", params: { seq: 3 } }, [])).toEqual([{ kind: "resync" }]);
  });

  it("names each job an update, a state event, or progress changed, and nothing when none did", () => {
    const touched = [touch({ isState: true }), touch({ isSize: true })];

    for (const method of ["job.updated", "job.state", "job.progress"]) {
      expect(searchEventsOf({ method, params: { seq: 4 } }, touched).map((event) => event.kind)).toEqual(["changed", "changed"]);
      expect(searchEventsOf({ method, params: { seq: 4 } }, [])).toEqual([]);
    }
  });
});

describe("isLookedAt", () => {
  const scope = (query: string, filters: Parameters<typeof isLookedAt>[1]["filters"]) => ({ query, filters });

  it("looks at a new name or input only when there is a query", () => {
    expect(isLookedAt(touch({ isName: true }), scope("report", {}))).toBe(true);
    expect(isLookedAt(touch({ isName: true }), scope("", { states: ["failed"] }))).toBe(false);
  });

  it("looks at a state change only for a state filter, a queue change only for a queue filter", () => {
    expect(isLookedAt(touch({ isState: true }), scope("report", {}))).toBe(false);
    expect(isLookedAt(touch({ isState: true }), scope("", { states: ["failed"] }))).toBe(true);
    expect(isLookedAt(touch({ isQueue: true }), scope("", { states: ["failed"] }))).toBe(false);
    expect(isLookedAt(touch({ isQueue: true }), scope("", { queue: "q1" }))).toBe(true);
  });

  it("looks at a size change only for a size filter, either bound", () => {
    expect(isLookedAt(touch({ isSize: true }), scope("report", { addedSince: 5 }))).toBe(false);
    expect(isLookedAt(touch({ isSize: true }), scope("", { minSize: 5 }))).toBe(true);
    expect(isLookedAt(touch({ isSize: true }), scope("", { maxSize: 5 }))).toBe(true);
  });
});
