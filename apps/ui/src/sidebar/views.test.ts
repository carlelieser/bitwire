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

  it("lists the states in the spec's order", () => {
    expect(STATE_ORDER).toEqual(["downloading", "queued", "waiting", "paused", "completed", "failed"]);
  });
});

describe("view keys", () => {
  const views: View[] = [ALL, { kind: "state", state: "failed" }, { kind: "queue", id: "01J" }];

  it.each(views)("round-trips %j", (view) => {
    expect(parseViewKey(viewKey(view))).toEqual(view);
  });

  it.each([null, "", "state:", "state:running", "queue:", "bogus"])("reads %j as no view", (key) => {
    expect(parseViewKey(key)).toBeUndefined();
  });

  it("keeps the All layout under the key it already has", () => {
    expect(viewKey(ALL)).toBe("all");
  });
});

describe("resolving a stored view", () => {
  const queue: View = { kind: "queue", id: "q1" };

  it("falls back to All when the queue no longer exists", () => {
    expect(resolveView(queue, ["q2"])).toEqual(ALL);
  });

  it("keeps a queue view that exists, and waits while queues load", () => {
    expect(resolveView(queue, ["q1", "q2"])).toEqual(queue);
    expect(resolveView(queue, null)).toEqual(queue);
  });

  it("names views for the list title", () => {
    const names = new Map([["q1", "Work"]]);

    expect([viewName(ALL, names), viewName({ kind: "state", state: "waiting" }, names), viewName(queue, names)]).toEqual(["All", "Waiting", "Work"]);
  });
});
