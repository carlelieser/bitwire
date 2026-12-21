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

  it("shows a refusal that starts with a setting key with the key spelled as the engine sent it", async () => {
    const refusal = "retry.base is longer than retry.cap";
    const { settings } = subject(() => Promise.reject(new Error(`engine error -32602: ${refusal}`)));

    expect(await settings.patch({ "retry.base": "1h" })).toBe(refusal);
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

  it("fixes a value that a variable or a flag sets and no other", async () => {
    const sources = {
      "connections.per_job": { layer: "environment", origin: "BITWIRE_CONNECTIONS_PER_JOB" },
      "update.check": { layer: "flag", origin: "--set" },
      "retry.cap": { layer: "file", origin: "/home/me/config.toml" },
      "retry.base": { layer: "stored" },
      "connections.global": { layer: "default" },
    };
    const { settings } = subject(() => Promise.resolve({ sources }));
    await settle();

    expect(settings.fixedBy("connections.per_job")).toBe("Set by the BITWIRE_CONNECTIONS_PER_JOB variable.");
    expect(settings.fixedBy("update.check")).toBe("Set by the --set flag the engine started with.");
    expect(settings.isEditable("connections.per_job")).toBe(false);
    expect(settings.isEditable("update.check")).toBe(false);
    for (const key of ["retry.cap", "retry.base", "connections.global"] as const) {
      expect(settings.fixedBy(key)).toBeUndefined();
      expect(settings.isEditable(key)).toBe(true);
    }
  });
});
