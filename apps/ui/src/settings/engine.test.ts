import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { createEngineSettings } from "./engine";

function subject(answer: (method: string) => Promise<unknown>) {
  let notify: (notification: EngineNotification) => void = () => undefined;
  const calls: unknown[][] = [];
  const transport = {
    call: (method: string, params?: unknown) => (calls.push([method, params]), answer(method)),
    listen: (listener: typeof notify) => ((notify = listener), () => undefined),
  } as unknown as EngineTransport;
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  return { settings, calls, send: (notification: EngineNotification) => notify(notification) };
}

const settle = () => new Promise((done) => setTimeout(done));

describe("engine settings", () => {
  it("shows what the engine answers to a change", async () => {
    const { settings, calls } = subject(() => Promise.resolve({ "connections.per_job": 4 }));

    expect(await settings.patch({ "connections.per_job": 4 })).toBeUndefined();

    expect(calls.at(-1)).toEqual(["settings.patch", { "connections.per_job": 4 }]);
    expect(settings.view()?.["connections.per_job"]).toBe(4);
  });

  it("keeps the value in effect and says why when refused", async () => {
    const { settings, send } = subject(() => Promise.reject(new Error("Too many.")));
    send({ method: "settings.changed", params: { seq: 1, settings: { "connections.per_job": 8 } } });

    expect(await settings.patch({ "connections.per_job": 99 })).toContain("Too many.");
    expect(settings.view()?.["connections.per_job"]).toBe(8);
    await settings.reset();
    expect(settings.resets()).toBe(0);
  });

  it("reads everything again after missed events", async () => {
    let attempts = 3;
    const { settings, send } = subject(() => Promise.resolve({ "retry.max_attempts": attempts }));
    await settle();
    expect(settings.view()?.["retry.max_attempts"]).toBe(3);

    attempts = 5;
    send({ method: "events.resync", params: {} });
    await settle();

    expect(settings.view()?.["retry.max_attempts"]).toBe(5);
    expect(settings.isReady()).toBe(true);
  });
});
