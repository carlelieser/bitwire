// What a plugin's sign-in retries, read page by page from an engine that
// answers in the order it is called, and retried as main's engine refuses
// a job that went (`refuses`) or as the bulk commands skip it (`skips`).
// Each race is a job removed or retried between the read and the retry,
// which the fake engine's job store changes at its nth read.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { failedJobsEngine, type RetryBehaviour } from "../testing/failedJobs";
import { retryWaiting } from "./signInRetry";

const waiting = (id: string): JobView => job(id, { state: "failed", error: { kind: "auth_required", message: "sign in" } } as Partial<JobView>);
const GATEWAY = { jobFields: () => ({ plugin: { id: "gh", name: "GitHub Releases" } }) };

/** The engine's jobs at each of its reads: the first, then from the second on. */
function changingAt(first: readonly JobView[], after: readonly JobView[]) {
  let reads = 0;
  return () => (++reads === 1 ? first : after);
}

describe("retrying the downloads a sign-in was for", () => {
  it("reads 2,500 failed downloads in three pages and retries them in one call", async () => {
    const all = Array.from({ length: 2_500 }, (_, index) => waiting(`w${index}`));
    const engine = failedJobsEngine(() => all);
    await retryWaiting(engine.jobs, GATEWAY, "gh");
    expect(engine.lists).toEqual([
      { states: ["failed"], limit: 1_000 },
      { states: ["failed"], limit: 1_000, cursor: "1000" },
      { states: ["failed"], limit: 1_000, cursor: "2000" },
    ]);
    expect(engine.retried.map((ids) => ids.length)).toEqual([2_500]);
  });

  it.each<[RetryBehaviour, string[][]]>([
    ["refuses", [["j1", "j3"], ["j1"]]],
    ["skips", [["j1", "j3"]]],
  ])("retries the rest, saying nothing, when a download was removed before the retry (%s)", async (behaviour, retried) => {
    const engine = failedJobsEngine(changingAt([waiting("j1"), waiting("j3")], [waiting("j1")]), { behaviour });
    await expect(retryWaiting(engine.jobs, GATEWAY, "gh")).resolves.toBeUndefined();
    expect(engine.retried).toEqual(retried);
  });

  it.each<[RetryBehaviour, string[][]]>([
    ["refuses", [["j3", "j1"], ["j1"]]],
    ["skips", [["j3", "j1"]]],
  ])("retries the rest when another window retried a download first, which stops main's engine midway (%s)", async (behaviour, retried) => {
    const engine = failedJobsEngine(changingAt([waiting("j3"), waiting("j1")], [{ ...waiting("j3"), state: "queued" }, waiting("j1")]), { behaviour });
    await expect(retryWaiting(engine.jobs, GATEWAY, "gh")).resolves.toBeUndefined();
    expect(engine.retried).toEqual(retried);
  });

  it("reads and retries again once at most, however often downloads go meanwhile", async () => {
    let reads = 0;
    const engine = failedJobsEngine(() => [waiting(`j${Math.floor(++reads / 2)}`)]);
    await expect(retryWaiting(engine.jobs, GATEWAY, "gh")).resolves.toBeUndefined();
    expect([engine.lists.length, engine.retried.length]).toEqual([2, 2]);
  });

  it("lets any other refusal through, for the window to say why", async () => {
    const busy = new EngineError({ code: 1001, message: "the engine is busy", data: { kind: "internal" } });
    const engine = failedJobsEngine(() => [waiting("j1")], { retryRefusal: busy });
    await expect(retryWaiting(engine.jobs, GATEWAY, "gh")).rejects.toBe(busy);
    expect(engine.retried).toEqual([["j1"]]);
  });
});
