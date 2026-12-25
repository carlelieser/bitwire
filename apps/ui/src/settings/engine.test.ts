import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { plain } from "../i18n";
import { type AllowedValues, EngineApi } from "../engine/rpc.gen";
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

  it("keeps the value in effect and says why when refused, by the row's label and without the key", async () => {
    const refusal = "connections.per_job must not exceed connections.per_host";
    const { settings, send } = subject(() => Promise.reject(new EngineError({ code: 1104, message: refusal, data: { kind: "invalid_input" } })));
    send({ method: "settings.changed", params: { seq: 1, settings: { "connections.per_job": 8 } } });

    const said = await settings.patch({ "connections.per_job": 99 });
    expect(plain(said?.text ?? "")).toMatch(/^Bitwire couldn't save .+: /);
    expect(plain(said?.text ?? "")).not.toContain("connections.per_job");
    expect(said).toMatchObject({ isUnknown: false, canRetry: false });
    expect(settings.view()?.["connections.per_job"]).toBe(8);
    await settings.reset();
    expect(settings.resets()).toBe(0);
  });

  it("words a refused speed limit from its field and rule, not from the engine's message", async () => {
    const data = { kind: "invalid_input", field: "limits.download", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } } as const;
    const { settings } = subject(() => Promise.reject(new EngineError({ code: 1104, message: "the engine's own words", data })));

    expect((await settings.patch({ "limits.download": "101GB" }))?.text).toBe("Enter a speed from 1 KB/s to 100 GB/s.");
  });

  it("words a refused value from what the setting allows, not from the engine's message", async () => {
    const refusal = (allowed: AllowedValues) => {
      const data = { kind: "invalid_input", path: "key", allowed } as const;
      return subject(() => Promise.reject(new EngineError({ code: 1104, message: "the engine's own words", data }))).settings;
    };

    expect((await refusal({ name: "wholeNumber", min: 1, max: 32 }).patch({ "connections.per_job": 99 }))?.text).toBe("Enter a whole number from 1 to 32.");
    expect((await refusal({ name: "oneOf", values: ["restart", "fail", "trust"] }).patch({}))?.text).toBe("Choose one of restart, fail, trust.");
    expect((await refusal({ name: "size", min: 262_144, max: 16_777_216 }).patch({}))?.text).toBe("Enter a size from 256 KiB to 16 MiB.");
    expect((await refusal({ name: "duration", min: 100, max: 3_600_000 }).patch({}))?.text).toBe("Enter a time from 100 milliseconds to 1 hour.");
  });

  it.each([
    ["a lost connection with an unknown outcome", () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }), { isUnknown: true, canRetry: true }],
    ["the engine away", () => new LinkError({ kind: "notConnected" }), { isUnknown: false, canRetry: true }],
    ["a store failure", () => new EngineError({ code: 1301, message: "disk is read-only", data: { kind: "storage" } }), { isUnknown: false, canRetry: true }],
    ["the engine's judgement of the value", () => new EngineError({ code: 1104, message: "too many", data: { kind: "invalid_input" } }), { isUnknown: false, canRetry: false }],
  ])("types %s on the result, whatever its words", async (_case, error, typed) => {
    const { settings } = subject(() => Promise.reject(error()));

    expect(await settings.patch({ "connections.per_job": 4 })).toMatchObject(typed);
    expect(await settings.reset()).toMatchObject(typed);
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

  it("shows no failure of a load out on an older connection once the engine's return was read again (#373)", async () => {
    const loads: { resolve: (settings: unknown) => void; reject: (error: unknown) => void }[] = [];
    const { settings, send } = subject(() => new Promise((resolve, reject) => loads.push({ resolve, reject })));
    await settle();
    send({ method: "events.resync", params: {} });
    loads[1]?.resolve({ "retry.max_attempts": 5 });
    await settle();

    loads[0]?.reject(new LinkError({ kind: "closed", cause: "early eof" }, { generation: 1, isStale: true }));
    await settle();

    expect(settings.failure()).toBeUndefined();
    expect(settings.view()?.["retry.max_attempts"]).toBe(5);
  });

  it("shows the failure of a load out on the newest connection", async () => {
    const { settings } = subject(() => Promise.reject(new LinkError({ kind: "closed", cause: "early eof" }, { generation: 2, isStale: false })));
    await settle();

    expect(settings.failure()).toBe("The engine connection closed: early eof.");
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

  it("locks a value the managed policy sets, and says whose policy it is", async () => {
    const sources = {
      "connections.per_job": { layer: "policy", origin: "/etc/bitwire/policy.toml" },
      "retry.cap": { layer: "stored" },
    };
    const { settings } = subject(() => Promise.resolve({ sources }));
    await settle();

    expect(settings.fixedBy("connections.per_job")).toBe("Set by your organization's policy.");
    expect(settings.isEditable("connections.per_job")).toBe(false);
    expect(settings.isPolicyLocked("connections.per_job")).toBe(true);
    expect(settings.isPolicyLocked("retry.cap")).toBe(false);
  });
});
