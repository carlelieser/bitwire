// The fake engine keeps the failure a waiting job waits to retry and shows
// it as `lastError` only while the job waits, as the engine does (#680).

import { describe, expect, it } from "vitest";

import type { JobStateEvent } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "./engine";
import { RETRYING_NAMES } from "./jobs";
import { PROXY_NOT_SET_NAMES } from "./proxyNotSetScenarios";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

function start(scenario = SCENARIOS.all) {
  const engine = new FakeEngine(scenario, NOW);
  const events: EngineNotification[] = [];
  engine.bus.listen((notification) => events.push(notification));
  const find = async (name: string) => (await engine.jobList()).jobs.find((entry) => entry.name === name);
  const told = () => events.filter((event) => event.method === "job.state").map((event) => event.params as JobStateEvent);
  return { engine, find, told };
}

describe("the failure a waiting job waits to retry", () => {
  it("is the proxy-not-set failure for the job waiting on a manual proxy with no host or port", async () => {
    const { find } = start(SCENARIOS["proxy-not-set"]);

    const waiting = await find(PROXY_NOT_SET_NAMES.waiting);

    expect(waiting?.lastError).toMatchObject({ kind: "network", detail: "proxy_not_set" });
    expect(waiting?.error).toBeUndefined();
  });

  it("goes from the view while the retried attempt runs and comes back with the next wait, told with each change", async () => {
    const { engine, find, told } = start();
    const name = RETRYING_NAMES[0] ?? "";
    const cause = (await find(name))?.lastError;

    engine.tick(NOW + 8);
    const running = await find(name);
    engine.tick(NOW + 16);
    const waiting = await find(name);

    expect(cause).toMatchObject({ kind: "network" });
    expect(running).toMatchObject({ state: "active" });
    expect(running?.lastError).toBeUndefined();
    expect(waiting).toMatchObject({ state: "waiting", lastError: cause });
    expect(told().map((event) => [event.current, event.lastError])).toEqual([
      ["active", undefined],
      ["waiting", cause],
    ]);
  });

  it("goes when the person pauses the waiting job", async () => {
    const { engine, find, told } = start(SCENARIOS["proxy-not-set"]);
    const waiting = await find(PROXY_NOT_SET_NAMES.waiting);

    await engine.jobPause({ ids: [waiting?.id ?? ""] });

    expect((await find(PROXY_NOT_SET_NAMES.waiting))?.lastError).toBeUndefined();
    expect(told().map((event) => [event.current, event.lastError])).toEqual([["paused", undefined]]);
  });
});
