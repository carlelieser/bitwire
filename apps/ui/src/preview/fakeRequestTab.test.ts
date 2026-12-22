import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeEngine } from "./engine";
import { SLOW_REQUEST_MS } from "./jobs";
import { FINISHED, NO_OPTIONS, EVERYTHING_SAVED, READ_LOCKED, SLOW } from "./requestJobs";
import { SCENARIOS } from "./scenario";

async function request() {
  const engine = new FakeEngine(SCENARIOS.request, 1_800_000_000);
  const jobs = (await engine.jobList()).jobs;
  const read = (name: string) => engine.jobGet({ id: jobs.find((entry) => entry.name === name)?.id ?? "", include: ["request"] });
  return { engine, jobs, read };
}

describe("the request scenario", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("shows saved headers and cookies, and a job with none", async () => {
    const { read } = await request();

    expect((await read(EVERYTHING_SAVED)).request).toMatchObject({ headerNames: ["Authorization", "X-Api-Key"], cookies: { count: 2, names: ["session", "theme"] } });
    expect((await read(NO_OPTIONS)).request).toEqual({});
  });

  it("has a finished job, which the editor can't open", async () => {
    const { jobs } = await request();

    expect(jobs.find((entry) => entry.name === FINISHED)?.state).toBe("complete");
  });

  it("answers the first read of a slow job late and the next at once", async () => {
    const { read } = await request();
    const answered = vi.fn();

    void read(SLOW).then(answered);
    await vi.advanceTimersByTimeAsync(SLOW_REQUEST_MS - 1);
    expect(answered).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(answered).toHaveBeenCalledTimes(1);

    await expect(read(SLOW)).resolves.toMatchObject({ name: SLOW });
  });

  it("fails reading as the keychain does", async () => {
    const { read } = await request();

    await expect(read(READ_LOCKED)).rejects.toMatchObject({ data: { kind: "storage", error: { detail: "credentials_unavailable" } } });
  });
});
