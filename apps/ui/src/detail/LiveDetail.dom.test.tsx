// The detail pane's read of the selected job, as the connection returns: a
// read lost with an older connection says nothing of the current one (#438).

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { createDetail } from "./live";

const settle = () => vi.advanceTimersByTimeAsync(0);

const disposers: (() => void)[] = [];
afterEach(() => disposers.splice(0).forEach((dispose) => dispose()));

function watched(failure: LinkError) {
  const api = { jobGet: () => Promise.reject(failure) } as unknown as EngineApi;
  return createRoot((dispose) => (disposers.push(dispose), createDetail(api, () => job("j1", { state: "paused" }), () => 1_000)));
}

describe("the selected job's detail after the connection returns", () => {
  it("shows no failure of a read lost with the older connection", async () => {
    const detail = watched(new LinkError({ kind: "closed", cause: "early eof" }, { generation: 1, isStale: true }));
    await settle();

    expect(detail.failure()).toBeUndefined();
  });

  it("shows the failure of a read on the current connection", async () => {
    const lost = new LinkError({ kind: "closed", cause: "early eof" }, { generation: 2, isStale: false });
    const detail = watched(lost);
    await settle();

    expect(detail.failure()).toBe(lost);
  });
});
