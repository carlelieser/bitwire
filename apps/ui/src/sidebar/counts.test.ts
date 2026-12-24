import { describe, expect, it } from "vitest";

import { jobCounts } from "../preview/fakeCounts";
import { type Counts, countOf, countsFromResult, sameCounts } from "./counts";
import type { JobView } from "../engine/rpc.gen";
import { ALL_JOB_STATES, job } from "./fixtures";
import { ALL } from "./views";

const countJobs = (jobs: readonly JobView[]): Counts => countsFromResult(jobCounts(jobs));

describe("counts from the engine's answer", () => {
  it("counts each job once in All, once in its state, and once in its queue", () => {
    const jobs = ALL_JOB_STATES.map((state, index) => job(`j${index}`, { state, queue: index < 4 ? "q1" : "q2" }));

    const counts = countJobs(jobs);

    expect(counts.all).toBe(10);
    expect(counts.states).toEqual({ downloading: 5, queued: 1, waiting: 1, paused: 1, completed: 1, failed: 1 });
    expect(counts.queues.get("q1")).toBe(4);
    expect(counts.queues.get("q2")).toBe(6);
  });

  it("counts each job in its own category, and a category without jobs as nothing", () => {
    const counts = countJobs([job("j1", { category: "audio" }), job("j2", { category: "audio" }), job("j3", { category: "isos" })]);

    expect(countOf(counts, { kind: "category", id: "audio" })).toBe(2);
    expect(countOf(counts, { kind: "category", id: "isos" })).toBe(1);
    expect(countOf(counts, { kind: "category", id: "video" })).toBe(0);
  });

  it("makes the state counts add up to All", () => {
    const counts = countJobs(ALL_JOB_STATES.map((state, index) => job(`j${index}`, { state })));

    expect(Object.values(counts.states).reduce((sum, count) => sum + count, 0)).toBe(counts.all);
  });

  it("counts nothing for no jobs, and for a queue without jobs", () => {
    const counts = countJobs([]);

    expect(countOf(counts, ALL)).toBe(0);
    expect(countOf(counts, { kind: "queue", id: "q9" })).toBe(0);
    expect(countOf(counts, { kind: "state", state: "failed" })).toBe(0);
  });

  it("moves a count when a job changes state, and says whether anything changed", () => {
    const before = countJobs([job("j1", { state: "active" }), job("j2")]);
    const after = countJobs([job("j1", { state: "failed" }), job("j2")]);

    expect(countOf(after, { kind: "state", state: "failed" })).toBe(1);
    expect(countOf(after, { kind: "state", state: "downloading" })).toBe(0);
    expect(sameCounts(before, after)).toBe(false);
    expect(sameCounts(before, countJobs([job("j1", { state: "starting" }), job("j2")]))).toBe(true);
  });

  it("tells a queue's count change from none", () => {
    expect(sameCounts(countJobs([job("j1", { queue: "a" })]), countJobs([job("j1", { queue: "b" })]))).toBe(false);
  });

  it("tells a category's count change from none", () => {
    expect(sameCounts(countJobs([job("j1", { category: "audio" })]), countJobs([job("j1", { category: "video" })]))).toBe(false);
  });
});
