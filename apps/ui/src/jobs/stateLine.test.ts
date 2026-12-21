import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { createRetryClock } from "./retryClock";
import { createStateLine } from "./stateLine";

describe("createStateLine", () => {
  let seconds = 0;

  beforeEach(() => {
    vi.useFakeTimers();
    seconds = 100;
  });

  afterEach(() => vi.useRealTimers());

  const start = (initial: Pick<JobView, "state" | "retryAt">) =>
    createRoot((dispose) => {
      const [job, setJob] = createSignal(initial);
      const line = createStateLine(job, createRetryClock(() => seconds));
      return { line, setJob, dispose };
    });

  it("counts down to the retry of a waiting job as time passes", () => {
    const { line, dispose } = start({ state: "waiting", retryAt: 130 });
    expect(line().label).toBe("Waiting · retry in 30 s");

    seconds = 125;
    vi.advanceTimersByTime(1000);

    expect(line().label).toBe("Waiting · retry in 5 s");
    dispose();
  });

  it("says plain Waiting once the retry time has passed", () => {
    const { line, dispose } = start({ state: "waiting", retryAt: 90 });

    expect(line().label).toBe("Waiting");
    dispose();
  });

  it("names other states without a countdown", () => {
    const { line, dispose } = start({ state: "queued" });

    expect(line().label).toBe("Queued");
    dispose();
  });
});
