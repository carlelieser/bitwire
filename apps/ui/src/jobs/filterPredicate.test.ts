import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { isListed } from "../preview/fakeSearch";
import { type FilterParams, jobPredicate } from "./filters";

const job = (id: string, changes: Partial<JobView>): JobView => ({ id, queue: "q1", name: id, input: `https://example.com/${id}`, state: "active", completedBytes: 0, createdAt: 100, category: "other", isCategoryChosen: false, conflict: "rename", ...changes });

const JOBS: readonly JobView[] = [
  job("failed-small", { state: "failed", totalBytes: 10, category: "audio" }),
  job("active-big", { state: "active", totalBytes: 1000, queue: "q2", category: "audio" }),
  job("paused-unknown", { state: "paused", createdAt: 200 }),
  job("empty", { state: "complete", totalBytes: 0, createdAt: 300, category: "video" }),
  job("old", { state: "queued", totalBytes: 500, createdAt: 50, category: "isos" }),
];

interface Case {
  name: string;
  params: FilterParams;
  listed: string[];
}

const CASES: Case[] = [
  { name: "no filter", params: {}, listed: ["failed-small", "active-big", "paused-unknown", "empty", "old"] },
  { name: "one state", params: { states: ["failed"] }, listed: ["failed-small"] },
  { name: "several states", params: { states: ["paused", "complete"] }, listed: ["paused-unknown", "empty"] },
  { name: "a queue", params: { queue: "q2" }, listed: ["active-big"] },
  { name: "a category", params: { category: "audio" }, listed: ["failed-small", "active-big"] },
  { name: "a person's category", params: { category: "isos" }, listed: ["old"] },
  { name: "a category no job is in", params: { category: "images" }, listed: [] },
  { name: "a category and a state", params: { category: "audio", states: ["active"] }, listed: ["active-big"] },
  { name: "a category and a queue", params: { category: "audio", queue: "q2" }, listed: ["active-big"] },
  { name: "added since a second a job was added in", params: { addedSince: 200 }, listed: ["paused-unknown", "empty"] },
  { name: "added before a second a job was added in", params: { addedBefore: 200 }, listed: ["failed-small", "active-big", "old"] },
  { name: "added in one second", params: { addedSince: 200, addedBefore: 201 }, listed: ["paused-unknown"] },
  { name: "at least 0 bytes leaves out an unknown size", params: { minSize: 0 }, listed: ["failed-small", "active-big", "empty", "old"] },
  { name: "at most a size leaves out an unknown size", params: { maxSize: 10 }, listed: ["failed-small", "empty"] },
  { name: "exactly a size", params: { minSize: 500, maxSize: 500 }, listed: ["old"] },
  { name: "at most 0 bytes", params: { maxSize: 0 }, listed: ["empty"] },
  { name: "all of them together", params: { states: ["failed", "active"], queue: "q1", category: "audio", addedSince: 100, addedBefore: 101, minSize: 1, maxSize: 99 }, listed: ["failed-small"] },
];

describe("the client's filter against the engine's job.list filter", () => {
  it.each(CASES)("both list the same jobs: $name", ({ params, listed }) => {
    const byEngine = JOBS.filter((entry) => isListed(entry, params, undefined)).map((entry) => entry.id);
    const byClient = JOBS.filter(jobPredicate(params)).map((entry) => entry.id);

    expect(byEngine).toEqual(listed);
    expect(byClient).toEqual(listed);
  });
});
