import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { ALL, type View } from "../sidebar/views";
import { JobTable } from "./table";

const failedView: View = { kind: "state", state: "failed" };
const queueView: View = { kind: "queue", id: "q1" };

function stateEvent(id: string, state: JobView["state"], overrides: Partial<JobView> = {}) {
  return { method: "job.state", params: { seq: 1, id, previous: "active", current: state, view: job(id, { state, ...overrides }) } };
}

describe("JobTable views", () => {
  it("lists only the jobs of the view", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed" }), job("j2", { state: "active" }), job("j3", { state: "failed" })]);

    table.setView(failedView);

    expect(table.ids()).toEqual(["j3", "j1"]);
    expect(table.size).toBe(2);
  });

  it("removes a job from the view when it leaves it, and says membership changed", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" }), job("j2", { state: "active" })]);
    table.setView({ kind: "state", state: "downloading" });

    expect(table.apply(stateEvent("j1", "complete"))).toBe("membership");

    expect(table.ids()).toEqual(["j2"]);
  });

  it("adds a job to the view when it joins it", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);
    table.setView(failedView);

    expect(table.apply(stateEvent("j1", "failed"))).toBe("membership");

    expect(table.ids()).toEqual(["j1"]);
  });

  it("leaves the list alone when a job changes state inside the view", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);
    table.setView({ kind: "state", state: "downloading" });

    expect(table.apply(stateEvent("j1", "verifying"))).toBe("rows");
    expect(table.ids()).toEqual(["j1"]);
  });

  it("leaves the list alone when a job outside the view changes", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);
    table.setView(failedView);

    expect(table.apply(stateEvent("j1", "paused"))).toBe("rows");
    expect(table.ids()).toEqual([]);
  });

  it("ignores a new job outside the view, and lists one inside", () => {
    const table = new JobTable();
    table.load([]);
    table.setView(failedView);

    table.apply({ method: "job.added", params: { seq: 1, job: job("j1", { state: "queued" }) } });
    expect(table.ids()).toEqual([]);

    table.apply({ method: "job.added", params: { seq: 2, job: job("j2", { state: "failed" }) } });
    expect(table.ids()).toEqual(["j2"]);
  });

  it("keeps a selected job that left the view until it is deselected", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" }), job("j2", { state: "active" })]);
    table.setView({ kind: "state", state: "downloading" });
    table.keep(new Set(["j1"]));

    table.apply(stateEvent("j1", "complete"));
    expect(table.ids()).toEqual(["j2", "j1"]);
    expect(table.isMember("j1")).toBe(false);

    expect(table.keep(new Set())).toBe(true);
    expect(table.ids()).toEqual(["j2"]);
  });

  it("says whether keeping changed the list", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" })]);
    table.setView({ kind: "state", state: "downloading" });

    expect(table.keep(new Set(["j1"]))).toBe(false);
  });

  it("drops what was kept when the view changes", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "active" }), job("j2", { state: "failed" })]);
    table.setView({ kind: "state", state: "downloading" });
    table.keep(new Set(["j1"]));

    table.setView(failedView);

    expect(table.ids()).toEqual(["j2"]);
  });

  it("orders a queue by position and every other view newest first", () => {
    const table = new JobTable();
    table.load([job("j1", { position: 2 }), job("j2", { position: 0 }), job("j3", { position: 1 }), job("j4", { queue: "q2", position: 0 })]);

    table.setView(queueView);
    expect(table.ids()).toEqual(["j2", "j3", "j1"]);

    table.setView(ALL);
    expect(table.ids()).toEqual(["j4", "j3", "j2", "j1"]);
  });

  it("reorders a queue when a job's position changes", () => {
    const table = new JobTable();
    table.load([job("j1", { position: 0 }), job("j2", { position: 1 })]);
    table.setView(queueView);

    table.apply({ method: "job.updated", params: { seq: 1, job: job("j1", { position: 2 }) } });

    expect(table.ids()).toEqual(["j2", "j1"]);
  });

  it("filters under a column sort too", () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed", name: "b" }), job("j2", { state: "failed", name: "a" }), job("j3", { state: "active", name: "c" })]);
    table.setSort({ key: "name", direction: "ascending" });

    table.setView(failedView);

    expect(table.ids()).toEqual(["j2", "j1"]);
  });
});

describe("JobTable search results", () => {
  const loaded = () => {
    const table = new JobTable();
    table.load([job("j1", { state: "failed" }), job("j2", { state: "active" }), job("j3", { state: "failed" })]);
    return table;
  };

  it("lists only the jobs a search found, and all of them again when it ends", () => {
    const table = loaded();

    expect(table.setMatches(new Set(["j1", "j2"]))).toBe(true);
    expect(table.ids()).toEqual(["j2", "j1"]);
    expect(table.setMatches(null)).toBe(true);

    expect(table.ids()).toEqual(["j3", "j2", "j1"]);
    expect(table.setMatches(null)).toBe(false);
  });

  it("applies the view to the results", () => {
    const table = loaded();
    table.setMatches(new Set(["j1", "j2"]));

    table.setView(failedView);
    expect(table.ids()).toEqual(["j1"]);
    table.setView(ALL);

    expect(table.ids()).toEqual(["j2", "j1"]);
  });

  it("keeps the results when a view is chosen, a job is added, or the jobs are loaded again", () => {
    const table = loaded();
    table.setMatches(new Set(["j1"]));

    table.apply({ method: "job.added", params: { seq: 1, job: job("j4") } });
    expect(table.ids()).toEqual(["j1"]);
    table.load([job("j1"), job("j2"), job("j4")]);

    expect(table.ids()).toEqual(["j1"]);
  });

  it("updates a job that is among the results in place", () => {
    const table = loaded();
    table.setMatches(new Set(["j2"]));

    expect(table.apply(stateEvent("j2", "complete"))).toBe("rows");

    expect(table.ids()).toEqual(["j2"]);
    expect(table.row("j2")?.job.state).toBe("complete");
  });

  it("calls a selected job that is no longer among the results outside, and lists it while kept", () => {
    const table = loaded();
    table.setMatches(new Set(["j2"]));
    table.keep(new Set(["j1"]));

    expect(table.ids()).toEqual(["j2", "j1"]);
    expect(table.isMember("j1")).toBe(false);
    expect(table.isMember("j2")).toBe(true);
  });

  it("counts the results among the rows, and not a selected job kept on screen outside them", () => {
    const table = loaded();
    table.setMatches(new Set(["j2", "j3"]));
    table.keep(new Set(["j1"]));

    expect(table.size).toBe(3);
    expect(table.members).toBe(2);
    table.keep(new Set());
    expect(table.members).toBe(2);
    table.setMatches(null);

    expect(table.members).toBe(3);
  });
});
