import { describe, expect, it } from "vitest";

import { ALL_JOB_STATES, job } from "./fixtures";
import { ALL, isInView, parseViewKey, resolveView, STATE_ORDER, type View, viewKey, viewName } from "./views";

const EXPECTED_STATE: Record<string, (typeof STATE_ORDER)[number]> = {
  queued: "queued",
  starting: "downloading",
  resolving: "downloading",
  active: "downloading",
  verifying: "downloading",
  post_processing: "downloading",
  waiting: "waiting",
  paused: "paused",
  complete: "completed",
  failed: "failed",
};

describe("view membership", () => {
  it.each(ALL_JOB_STATES)("puts a %s job in All and in exactly one state view", (state) => {
    const subject = job("j1", { state });

    const inStates = STATE_ORDER.filter((candidate) => isInView({ kind: "state", state: candidate }, subject));

    expect(isInView(ALL, subject)).toBe(true);
    expect(inStates).toEqual([EXPECTED_STATE[state]]);
  });

  it("puts a job in its own queue's view only", () => {
    const subject = job("j1", { queue: "q1" });

    expect(isInView({ kind: "queue", id: "q1" }, subject)).toBe(true);
    expect(isInView({ kind: "queue", id: "q2" }, subject)).toBe(false);
  });

  it("puts a job in its own category's view only", () => {
    const subject = job("j1", { category: "audio" });

    expect(isInView({ kind: "category", id: "audio" }, subject)).toBe(true);
    expect(isInView({ kind: "category", id: "video" }, subject)).toBe(false);
  });

  it("lists the states in the spec's order", () => {
    expect(STATE_ORDER).toEqual(["downloading", "queued", "waiting", "paused", "completed", "failed"]);
  });
});

describe("view keys", () => {
  const views: View[] = [ALL, { kind: "state", state: "failed" }, { kind: "queue", id: "01J" }, { kind: "category", id: "disk_images" }];

  it.each(views)("round-trips %j", (view) => {
    expect(parseViewKey(viewKey(view))).toEqual(view);
  });

  it.each([null, "", "state:", "state:running", "queue:", "category:", "bogus"])("reads %j as no view", (key) => {
    expect(parseViewKey(key)).toBeUndefined();
  });

  it("keeps the All layout under the key it already has", () => {
    expect(viewKey(ALL)).toBe("all");
  });
});

describe("resolving a stored view", () => {
  const queue: View = { kind: "queue", id: "q1" };
  const category: View = { kind: "category", id: "isos" };
  const known = { queues: ["q1", "q2"], categories: ["audio", "isos"] };

  it("falls back to All when the queue or the category no longer exists", () => {
    expect(resolveView(queue, { ...known, queues: ["q2"] })).toEqual(ALL);
    expect(resolveView(category, { ...known, categories: ["audio"] })).toEqual(ALL);
  });

  it("keeps a queue or category view that exists, and waits while its list loads", () => {
    expect(resolveView(queue, known)).toEqual(queue);
    expect(resolveView(category, known)).toEqual(category);
    expect(resolveView(queue, { ...known, queues: null })).toEqual(queue);
    expect(resolveView(category, { ...known, categories: null })).toEqual(category);
  });

  it("keeps All and a state whatever is known", () => {
    const state: View = { kind: "state", state: "failed" };

    expect([resolveView(ALL, { queues: [], categories: [] }), resolveView(state, { queues: [], categories: [] })]).toEqual([ALL, state]);
  });

  it("names views for the list title", () => {
    const names = { queues: new Map([["q1", "Work"]]), categories: new Map([["isos", "ISOs"]]) };

    expect([ALL, { kind: "state", state: "waiting" } as View, queue, category].map((view) => viewName(view, names))).toEqual(["All", "Waiting", "Work", "ISOs"]);
  });
});
