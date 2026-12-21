import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { EngineStatus } from "../engine/rpc.gen";
import { createHistory } from "./history";

const settle = () => new Promise((done) => setTimeout(done));

function status(hasHadJobs: boolean): EngineStatus {
  return { version: "1", runningJobs: 0, queuedJobs: 0, pausedJobs: 0, hasHadJobs };
}

function start(answer: Promise<EngineStatus>, hasJobs = () => false) {
  const failures: unknown[] = [];
  const history = createRoot(() => createHistory({ engineStatus: () => answer }, hasJobs, (error) => failures.push(error)));
  return { history, failures };
}

describe("createHistory", () => {
  it("is unknown until the engine answers, then says what it reported", async () => {
    const { history } = start(Promise.resolve(status(false)));
    expect(history()).toBeUndefined();

    await settle();
    expect(history()).toBe(false);
  });

  it("counts a cleared history as having had jobs", async () => {
    const { history } = start(Promise.resolve(status(true)));
    await settle();

    expect(history()).toBe(true);
  });

  it("knows jobs were added once it has seen one, whatever the engine said at first", async () => {
    const [hasJobs, setJobs] = createSignal(false);
    const { history } = start(Promise.resolve(status(false)), hasJobs);
    await settle();
    setJobs(true);
    setJobs(false);

    expect(history()).toBe(true);
  });

  it("stays unknown and reports a failure", async () => {
    const { history, failures } = start(Promise.reject(new Error("engine gone")));
    await settle();

    expect(history()).toBeUndefined();
    expect(failures).toEqual([new Error("engine gone")]);
  });
});
