// The fake engine numbers jobs as the engine does: one sequence across every
// queue, which a job keeps when it finishes or fails (ARCHITECTURE §9.2).

import { describe, expect, it } from "vitest";

import type { ListSort } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const SUM = "ab".repeat(32);
const BY_POSITION: ListSort = { by: "position", direction: "ascending" };

function start() {
  const engine = new FakeEngine(SCENARIOS.integrity, NOW);
  const run = (seconds: number) => {
    for (let second = 1; second <= seconds; second += 1) {
      engine.tick(NOW + second);
    }
  };
  const byPosition = async () => (await engine.jobList({ sort: BY_POSITION })).jobs;
  const add = async (name: string, checksum: string) => (await engine.jobAdd({ inputs: [{ input: "https://example.com/small-file.bin", name, checksum }] })).jobs[0];
  return { engine, run, byPosition, add };
}

describe("job positions in the fake engine", () => {
  it("numbers every job once, finished ones too", async () => {
    const jobs = await start().byPosition();

    expect(jobs.map((entry) => entry.position)).toEqual(jobs.map((_, index) => index));
    expect(jobs.some((entry) => entry.state === "complete")).toBe(true);
  });

  it("keeps a failed job where its number puts it", async () => {
    const { run, byPosition, add } = start();
    const added = await add("mine.bin", `sha256:${SUM.slice(0, -4)}dead`);
    const before = (await byPosition()).map((entry) => entry.id);

    run(30);

    const after = await byPosition();
    expect(after.find((entry) => entry.id === added?.id)).toMatchObject({ state: "failed", position: added?.position });
    expect(after.map((entry) => entry.id)).toEqual(before);
  });

  it("keeps a finished job where its number puts it", async () => {
    const { run, byPosition, add } = start();
    const added = await add("mine.bin", `sha256:${SUM}`);
    const before = (await byPosition()).map((entry) => entry.id);

    run(30);

    const after = await byPosition();
    expect(after.find((entry) => entry.id === added?.id)).toMatchObject({ state: "complete", position: added?.position });
    expect(after.map((entry) => entry.id)).toEqual(before);
  });

  it("puts an added job after every job of every queue", async () => {
    const { byPosition, add } = start();
    const added = await add("mine.bin", `sha256:${SUM}`);

    expect((await byPosition()).at(-1)?.id).toBe(added?.id);
  });
});
