import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobPauseParams } from "../engine/rpc.gen";
import { commandRunner } from "../jobs/failure";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const UNKNOWN = "01J00000000000000000000000";

async function setup() {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  const jobs = (await engine.jobList()).jobs;
  const named = (name: string) => jobs.find((entry) => entry.name === name)?.id ?? "";
  return { engine, running: named("ubuntu-26.04-desktop-amd64.iso"), complete: named("complete-example.pdf") };
}

describe("commands on jobs named by id, as the engine answers them", () => {
  it("skip a job that is gone or in a state they do not take, and change the rest", async () => {
    const { engine, running, complete } = await setup();

    const paused = await engine.jobPause({ ids: [UNKNOWN, running, complete] });

    expect(paused.changedCount).toBe(1);
    expect(paused.jobs.map((entry) => entry.id)).toEqual([running]);
    expect(paused.skippedCount).toBe(2);
    expect(paused.skipped).toEqual([
      { id: UNKNOWN, reason: "gone" },
      { id: complete, reason: "not_allowed" },
    ]);
  });

  it("leave a job outside the group the removal expects", async () => {
    const { engine, complete } = await setup();

    const removed = await engine.jobRemove({ ids: [complete], deleteData: true, expect: "unfinished" });

    expect([removed.removedCount, removed.trashedCount]).toEqual([0, 0]);
    expect(removed.skipped).toEqual([{ id: complete, reason: "state_changed" }]);
    expect((await engine.jobGet({ id: complete })).state).toBe("complete");
  });

  it("tell the person how many of the selection were left as they were", async () => {
    const { engine, running, complete } = await setup();
    const queue = new ToastQueue();
    const shown = new Promise<string>((resolve) => {
      queue.show = (toast) => {
        resolve(toast.message);
        return 0;
      };
    });

    const api = new EngineApi({ call: (_method, params) => engine.jobPause(params as JobPauseParams) });

    commandRunner(api, queue)("pause", [running, complete]);

    expect(await shown).toBe("Couldn't pause 1 of 2 downloads.");
  });
});
