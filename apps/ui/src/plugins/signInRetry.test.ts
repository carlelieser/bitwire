// What a plugin's sign-in retries, read page by page from an engine that
// answers in the order it is called.

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { failedJobsEngine } from "../testing/failedJobs";
import { waitingOnSignIn } from "./signInRetry";

const waiting = (id: string): JobView => job(id, { state: "failed", error: { kind: "auth_required", message: "sign in" } } as Partial<JobView>);
const GATEWAY = { jobFields: () => ({ plugin: { id: "gh", name: "GitHub Releases" } }) };

describe("retrying the downloads a sign-in was for", () => {
  it("reads 2,500 failed downloads in three pages and retries them in one call", async () => {
    const all = Array.from({ length: 2_500 }, (_, index) => waiting(`w${index}`));
    const engine = failedJobsEngine(() => all);
    await engine.jobs.retry(await waitingOnSignIn(engine.jobs, GATEWAY, "gh"));
    expect(engine.lists).toEqual([
      { states: ["failed"], limit: 1_000 },
      { states: ["failed"], limit: 1_000, cursor: "1000" },
      { states: ["failed"], limit: 1_000, cursor: "2000" },
    ]);
    expect(engine.retried.map((ids) => ids.length)).toEqual([2_500]);
  });
});
