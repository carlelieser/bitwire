import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeEngine } from "./engine";
import { SLOW_REQUEST_MS } from "./jobs";
import readme from "../../README.md?raw";
import { FINISHED, NO_OPTIONS, EVERYTHING_SAVED, READ_LOCKED, RECOVERS, SLOW } from "./requestJobs";
import { READS_BEFORE_RECOVERY } from "./fakeKeychain";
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

  it("answers every read of a slow job late, on each visit", async () => {
    const { read } = await request();
    const answered = vi.fn();

    for (const visit of [1, 2]) {
      void read(SLOW).then(answered);
      await vi.advanceTimersByTimeAsync(SLOW_REQUEST_MS - 1);
      expect(answered).toHaveBeenCalledTimes(visit - 1);
      await vi.advanceTimersByTimeAsync(1);
      expect(answered).toHaveBeenCalledTimes(visit);
    }
  });

  it("fails the reads of a locked keychain that opens, then answers, and fails the next visit again", async () => {
    const { read } = await request();

    for (const visit of [1, 2]) {
      for (let failed = 0; failed < READS_BEFORE_RECOVERY; failed += 1) {
        await expect(read(RECOVERS)).rejects.toMatchObject({ data: { error: { detail: "credentials_unavailable" } } });
      }
      await expect(read(RECOVERS), `visit ${visit}`).resolves.toMatchObject({ name: RECOVERS });
    }
  });

  it("names every job it seeds, in its description and in the README", async () => {
    const { jobs } = await request();
    const row = readme.split("\n").find((line) => line.startsWith("| `request` |")) ?? "";

    for (const { name } of jobs.filter((entry) => entry.name.startsWith("options-"))) {
      const word = name.replace(/\.iso$/, "");
      expect(SCENARIOS.request.description, name).toContain(word);
      expect(row, name).toContain(word);
    }
  });

  it("fails reading as the keychain does", async () => {
    const { read } = await request();

    await expect(read(READ_LOCKED)).rejects.toMatchObject({ data: { kind: "storage", error: { detail: "credentials_unavailable" } } });
  });
});
