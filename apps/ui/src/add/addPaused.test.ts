// **Add paused** stores its jobs paused in the add's own call, so a running
// queue with a free slot never starts one (ARCHITECTURE §9.2).

import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { checking } from "./model";
import { submit } from "./submit";

const NOW = 1_800_000_000;
const RUNNING = "https://files.example/running.bin";
const PAUSED = "https://files.example/paused.bin";

describe("Add paused", () => {
  it("never starts a job added paused into a running queue with a free slot", async () => {
    const { api, engine, calls } = await fakeApi("empty");
    await submit(api, { entries: [checking(RUNNING)], folder: "", isPaused: false });
    engine.tick(NOW + 1);
    expect((await api.jobList({})).jobs.map((job) => job.state)).toEqual(["active"]);
    const announced: string[] = [];
    engine.bus.listen(({ method, params }) => {
      const job = (params as { job?: JobView }).job;
      if (job?.input === PAUSED) {
        announced.push(`${method} ${job.state}`);
      }
    });

    await submit(api, { entries: [checking(PAUSED)], folder: "", isPaused: true });
    engine.tick(NOW + 2);
    engine.tick(NOW + 3);

    expect(announced).toEqual(["job.added paused"]);
    expect(calls.map(([method]) => method)).not.toContain("job.pause");
    const added = (await api.jobList({})).jobs.find((job) => job.input === PAUSED);
    expect(added).toMatchObject({ state: "paused", pausedReason: "user" });
  });
});
