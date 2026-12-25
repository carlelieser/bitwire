import { describe, expect, it } from "vitest";

import { LinkError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineChange } from "../engine/transport";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";
import { FakeTransport, handlerName, type Timers } from "./transport";

const NOW = 1_800_000_000;

function manualTimers() {
  const pending: (() => void)[] = [];
  const timers: Timers = { after: (run) => void pending.push(run) };
  return { timers, fire: () => pending.splice(0).forEach((run) => run()) };
}

describe("handlerName", () => {
  it("names methods as the generated client does", () => {
    expect(handlerName("job.add")).toBe("jobAdd");
    expect(handlerName("engine.pauseAll")).toBe("enginePauseAll");
  });

  it("matches a fake engine method for every method the client can call", async () => {
    const wire: string[] = [];
    const api = new EngineApi({ call: (method) => (wire.push(method), Promise.resolve(null)) });
    for (const name of Object.getOwnPropertyNames(EngineApi.prototype).filter((entry) => entry !== "constructor")) {
      await (api as unknown as Record<string, (params: unknown) => Promise<unknown>>)[name]?.({});
    }
    const engine = new FakeEngine(SCENARIOS.all, NOW);

    expect(wire.length).toBeGreaterThan(20);
    expect(wire.filter((method) => typeof Reflect.get(engine, handlerName(method)) !== "function")).toEqual([]);
  });
});

describe("FakeTransport", () => {
  const transportFor = (name: keyof typeof SCENARIOS, timers?: Timers) => new FakeTransport(new FakeEngine(SCENARIOS[name], NOW), SCENARIOS[name].connection, timers);

  it("answers calls through the generated client", async () => {
    const transport = transportFor("all");
    await transport.connect();

    const queues = await new EngineApi(transport).queueList();

    expect(queues.queues.map((queue) => queue.name)).toContain("Overnight");
  });

  it("holds a change until the connection drops, then rejects it as lost with an unknown outcome, while reads are answered", async () => {
    const { timers, fire } = manualTimers();
    const transport = transportFor("unknown-outcome", timers);
    await transport.connect();
    const api = new EngineApi(transport);

    const paused = api.jobPause({ ids: ["a"] });
    const queues = await api.queueList();
    fire();

    expect(queues.queues.length).toBeGreaterThan(0);
    await expect(paused).rejects.toMatchObject({ isOutcomeUnknown: true, generation: 1 });
  });

  it("holds a queue deletion too, so the Delete question can be seen waiting and lost", async () => {
    const { timers, fire } = manualTimers();
    const transport = transportFor("unknown-outcome", timers);
    await transport.connect();
    const api = new EngineApi(transport);

    const removed = api.queueRemove({ id: "q-work" });
    fire();

    await expect(removed).rejects.toMatchObject({ isOutcomeUnknown: true, generation: 1 });
  });

  it("rejects as the shell does when the engine is not connected", async () => {
    await expect(transportFor("all").call("job.list")).rejects.toEqual(new LinkError({ kind: "notConnected" }));
  });

  it("refuses a call too large for one message before sending it, and stays connected", async () => {
    const transport = transportFor("empty");
    await transport.connect();
    const api = new EngineApi(transport);

    const refusal = api.jobAdd({ inputs: [`https://files.example/a.bin?p=${"x".repeat(16 * 1024 * 1024)}`] });

    await expect(refusal).rejects.toMatchObject({ failure: { kind: "tooLarge", limit: 16 * 1024 * 1024 } });
    expect((await api.jobCounts()).all).toBe(0);
  });

  it("refuses a start with the cause and reason", async () => {
    await expect(transportFor("start-failed-config").connect()).rejects.toEqual({
      kind: "failed",
      cause: "config.toml line 4: unknown key.",
      reason: "invalidConfiguration",
      generation: 0,
    });
  });

  it("refuses a start under an invalid policy with the organization's cause and reason", async () => {
    await expect(transportFor("start-failed-policy").connect()).rejects.toEqual({
      kind: "failed",
      cause: "Your organization's policy for Bitwire can't be applied: /etc/bitwire/policy.toml: connections.per_job must be 1 to 32. Contact your administrator.",
      reason: "invalidPolicy",
      generation: 0,
    });
  });

  it("stops after the planned time, answers stopped to the first reconnect, and connects on the second, telling every window of it", async () => {
    const { timers, fire } = manualTimers();
    const transport = transportFor("engine-reconnects", timers);
    const changes: EngineChange[] = [];
    transport.watch((change) => changes.push(change));
    await transport.connect();

    fire();
    await expect(transport.connect()).rejects.toEqual({ kind: "stopped", generation: 1 });
    const info = await transport.connect();

    expect(changes).toEqual([{ kind: "stopped" }, { kind: "connected", info }]);
    expect(info.apiVersion).toBe(1);
    expect(info.generation).toBe(2);
  });

  it("never comes back when the plan has no recovery: stopped twice, then Start failed from the third failed start, as the shell tells it (#433)", async () => {
    const { timers, fire } = manualTimers();
    const transport = transportFor("engine-stops", timers);
    const changes: EngineChange[] = [];
    transport.watch((change) => changes.push(change));
    await transport.connect();
    fire();
    const failed = { kind: "failed", cause: "The engine is not running.", generation: 1 };

    await expect(transport.connect()).rejects.toEqual({ kind: "stopped", generation: 1 });
    await expect(transport.connect()).rejects.toEqual({ kind: "stopped", generation: 1 });
    await expect(transport.connect()).rejects.toEqual(failed);
    await expect(transport.connect()).rejects.toEqual(failed);

    expect(changes).toEqual([{ kind: "stopped" }, failed]);
  });
});
