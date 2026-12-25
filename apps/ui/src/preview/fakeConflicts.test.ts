import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { isStillBlocked } from "./fakeConflicts";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const FINISHED = "complete-second-example.zip";
const LINK = "https://files.example.org/a.zip";

describe("file name clashes in the fake engine", () => {
  it("fixes each job's policy when it is added, from its own options, the shared ones, or the setting", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    await fake.settingsPatch({ "storage.conflict": "fail" });
    const inputs = [LINK, { input: `${LINK}?2`, options: { conflict: "rename" as const } }];

    const shared = await fake.jobAdd({ inputs, options: { conflict: "skip" } });
    const setting = await fake.jobAdd({ inputs: [`${LINK}?3`] });

    expect([...shared.jobs, ...setting.jobs].map((job) => job.conflict)).toEqual(["skip", "rename", "fail"]);
  });

  it("leaves out a skip input whose own name a finished download has, and adds the rest", async () => {
    const fake = new FakeEngine(SCENARIOS.all, NOW);
    const inputs = [{ input: LINK, name: FINISHED }, { input: `${LINK}?2`, name: "fresh.zip" }];

    const result = await fake.jobAdd({ inputs, options: { conflict: "skip" } });

    expect(result.notAdded).toEqual([{ index: 0, reason: "file_exists" }]);
    expect(result.jobs.map((job) => job.name)).toEqual(["fresh.zip"]);
  });

  it("refuses overwrite for an input without its own name, where the overwrite was given", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const own = { input: LINK, options: { conflict: "overwrite" as const } };

    await expect(fake.jobAdd({ inputs: [LINK], options: { conflict: "overwrite" } })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "conflict", path: "options.conflict" },
    });
    await expect(fake.jobAdd({ inputs: [{ input: LINK, name: "a.zip" }, own] })).rejects.toMatchObject({
      data: { kind: "invalid_input", field: "conflict", path: "inputs[1].options.conflict" },
    });
    expect((await fake.jobList({})).jobs).toEqual([]);
  });
});

describe("retrying a download a name clash stopped", () => {
  const failedNamed = (fake: FakeEngine, name: string) => fake.jobList({}).then((list) => list.jobs.find((job) => job.state === "failed" && job.name === name));

  it("fails again while a file has the name, and runs once it is free", async () => {
    const fake = new FakeEngine(SCENARIOS["file-conflicts"], NOW);
    const held = await failedNamed(fake, "report.pdf");
    const freed = await failedNamed(fake, "appeared-while-fetching.zip");

    const again = await fake.jobRetry({ ids: [held?.id ?? "", freed?.id ?? ""] });

    expect(again.jobs.map((job) => [job.name, job.state])).toEqual([["report.pdf", "failed"], ["appeared-while-fetching.zip", "queued"]]);
  });

  it("fails again for a folder, which nothing frees, until the job is renamed", async () => {
    const fake = new FakeEngine(SCENARIOS["file-conflicts"], NOW);
    const folder = await failedNamed(fake, "folder-in-the-way.zip");
    const id = folder?.id ?? "";

    expect((await fake.jobRetry({ ids: [id] })).jobs[0]?.state).toBe("failed");
    expect((await fake.jobRetry({ ids: [id] })).jobs[0]?.error?.detail).toBe("folder_in_the_way");
  });

  it("fails again for a file at a torrent's folder name, which nothing frees", () => {
    const blocked = { name: "album", error: { kind: "file_exists", message: "", detail: "file_in_the_way" } } as JobView;

    expect(isStillBlocked([], blocked)).toBe(true);
  });
});
