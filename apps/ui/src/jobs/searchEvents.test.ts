import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { searchEventOf } from "./searchEvents";

const job = { id: "j1", createdAt: 42 } as JobView;

describe("searchEventOf", () => {
  it("names a job added or removed, and events lost", () => {
    expect(searchEventOf({ method: "job.added", params: { seq: 1, job } }, "membership")).toEqual({ kind: "added", createdAt: 42 });
    expect(searchEventOf({ method: "job.removed", params: { seq: 2, id: "j1" } }, "membership")).toEqual({ kind: "removed", id: "j1" });
    expect(searchEventOf({ method: "events.resync", params: { seq: 3 } }, "resync")).toEqual({ kind: "resync" });
  });

  it("names a job only when its name or input changed, whether an update or a state event says so", () => {
    const update = { method: "job.updated", params: { seq: 4, job } };
    const state = { method: "job.state", params: { seq: 5, id: "j1", previous: "queued", current: job.state, view: job } };

    expect(searchEventOf(update, "identity")).toEqual({ kind: "renamed", id: "j1", createdAt: 42 });
    expect(searchEventOf(state, "identity")).toEqual({ kind: "renamed", id: "j1", createdAt: 42 });
    expect(searchEventOf(update, "rows")).toBeUndefined();
    expect(searchEventOf(state, "membership")).toBeUndefined();
  });

  it("says nothing of progress", () => {
    expect(searchEventOf({ method: "job.progress", params: { seq: 6, jobs: [] } }, "rows")).toBeUndefined();
  });
});
