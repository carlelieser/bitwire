import { describe, expect, it } from "vitest";

import { followShownJobs } from "./shownJobs";

function shell(waiting: string[]) {
  let held = waiting;
  const listeners = new Set<() => void>();
  return {
    activate: (ids: string[]) => {
      held = ids;
      listeners.forEach((listener) => listener());
    },
    source: {
      listen: (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener)),
      take: () => {
        const ids = held;
        held = [];
        return Promise.resolve(ids);
      },
    },
  };
}

const flush = () => Promise.resolve().then(() => undefined);

describe("followShownJobs", () => {
  it("shows the jobs a notification asked for before the window started", async () => {
    const shown: string[][] = [];

    followShownJobs(shell(["job-1"]).source, (ids) => shown.push(ids));
    await flush();

    expect(shown).toEqual([["job-1"]]);
  });

  it("shows nothing at the start when nothing waited", async () => {
    const shown: string[][] = [];

    followShownJobs(shell([]).source, (ids) => shown.push(ids));
    await flush();

    expect(shown).toEqual([]);
  });

  it("shows the jobs of each later notification once", async () => {
    const desktop = shell([]);
    const shown: string[][] = [];
    followShownJobs(desktop.source, (ids) => shown.push(ids));
    await flush();

    desktop.activate(["job-1", "job-2"]);
    await flush();
    desktop.activate(["job-3"]);
    await flush();

    expect(shown).toEqual([["job-1", "job-2"], ["job-3"]]);
  });

  it("stops following when the window is gone", async () => {
    const desktop = shell([]);
    const shown: string[][] = [];
    const stop = followShownJobs(desktop.source, (ids) => shown.push(ids));
    await flush();

    stop();
    desktop.activate(["job-1"]);
    await flush();

    expect(shown).toEqual([]);
  });
});
