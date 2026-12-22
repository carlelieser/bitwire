import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { READ_LOCKED, READ_LOST, SAVE_LOCKED } from "./requestJobs";
import { SCENARIOS } from "./scenario";

async function job(name: string) {
  const engine = new FakeEngine(SCENARIOS["request-options"], 1_800_000_000);
  const found = (await engine.jobList()).jobs.find((entry) => entry.name === name);
  return { engine, id: found?.id ?? "" };
}

describe("the fake keychain", () => {
  it("fails reading a job's saved options as the engine does, with the detail", async () => {
    const locked = await job(READ_LOCKED);
    const lost = await job(READ_LOST);

    await expect(locked.engine.jobGet({ id: locked.id, include: ["request"] })).rejects.toMatchObject({ data: { kind: "storage", error: { detail: "credentials_unavailable" } } });
    await expect(lost.engine.jobGet({ id: lost.id, include: ["request"] })).rejects.toMatchObject({ data: { kind: "storage", error: { detail: "credentials_unreadable" } } });
    await expect(locked.engine.jobGet({ id: locked.id })).resolves.toMatchObject({ id: locked.id });
  });

  it("fails sealing new options on save but not a rename, which needs no keychain", async () => {
    const { engine, id } = await job(SAVE_LOCKED);

    await expect(engine.jobUpdate({ id, cookies: "a=1" })).rejects.toMatchObject({ data: { kind: "storage", error: { detail: "credentials_unavailable" } } });
    await expect(engine.jobUpdate({ id, name: "renamed.iso" })).resolves.toMatchObject({ name: "renamed.iso" });
  });
});
