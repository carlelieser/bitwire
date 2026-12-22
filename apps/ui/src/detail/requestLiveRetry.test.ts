import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobView, type RequestView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { refused } from "../preview/refusals";
import { job } from "../sidebar/fixtures";
import { FIRST, SECOND, settle } from "../testing/requestHarness";
import { createRequest } from "./requestLive";

/** An engine whose reads wait: each `job.get` is answered when the test says so. */
function stubEngine() {
  const answers: { succeed: (view: RequestView) => void; fail: (error: unknown) => void }[] = [];
  const api = new EngineApi({
    call: () =>
      new Promise<JobView>((resolve, reject) => {
        answers.push({ succeed: (request) => resolve({ request } as JobView), fail: reject });
      }),
  });
  return { api, answers };
}

const unreadable = () => refused({ kind: "storage", error: { kind: "storage", detail: "credentials_unreadable" } }, "the credential store could not be reached");

/** The tab's read of one job on a stub engine; `bump` is an event that changes the job's revision. */
function open() {
  const fake = stubEngine();
  return createRoot((dispose) => {
    const [row, setRow] = createSignal<Row>({ job: job("j1", { state: "paused" }), speed: 0, connections: 0, revision: 0 });
    const live = createRequest(fake.api, row, { isVisible: () => true, isConnected: () => true });
    const bump = () => setRow({ ...row(), revision: row().revision + 1 });
    return { ...fake, live, bump, dispose };
  });
}

describe("createRequest, a retry the person asked for", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("stays busy through a revision bump, with one read on the wire and no stale answer shown", async () => {
    const fake = open();
    await settle();
    fake.answers[0]?.fail(unreadable());
    await settle();
    expect(fake.live.failure()).toBeDefined();

    fake.live.retry();
    await settle();
    expect(fake.answers).toHaveLength(2);
    expect(fake.live.isRetrying()).toBe(true);

    fake.bump();
    await settle();
    expect(fake.answers).toHaveLength(2);
    expect(fake.live.isRetrying()).toBe(true);

    fake.answers[1]?.succeed(SECOND);
    await settle();
    expect(fake.answers).toHaveLength(3);
    expect(fake.live.request()).toBeUndefined();
    expect(fake.live.failure()).toBeDefined();
    expect(fake.live.isRetrying()).toBe(true);

    fake.answers[2]?.succeed(FIRST);
    await settle();
    expect(fake.live.request()).toEqual(FIRST);
    expect(fake.live.failure()).toBeUndefined();
    expect(fake.live.isRetrying()).toBe(false);
    expect(fake.answers).toHaveLength(3);
    fake.dispose();
  });
});
