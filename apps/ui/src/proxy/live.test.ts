import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { RETRY_FIRST_MS } from "../detail/retry";
import { EngineApi, type SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";
import { createLiveProxy } from "./live";

type Answer = { succeed: (settings: SettingsView) => void; fail: (error: unknown) => void };

/** An engine whose `settings.get` waits: each read is answered when the test says so. */
function stubEngine() {
  const answers: Answer[] = [];
  const listeners = new Set<(notification: EngineNotification) => void>();
  const api = new EngineApi({
    call: () =>
      new Promise<SettingsView>((resolve, reject) => {
        answers.push({ succeed: resolve, fail: reject });
      }),
  });
  const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) } as EngineTransport;
  const send = (method: string, params: unknown) => listeners.forEach((listener) => listener({ method, params }));
  return { api, transport, answers, send, listening: () => listeners.size };
}

const settings = (mode: string, host?: string): SettingsView =>
  ({ "proxy.mode": mode, "proxy.manual.type": "http", "proxy.manual.host": host, "proxy.manual.port": host === undefined ? undefined : 8080, "proxy.remote_dns": true, "proxy.bypass": ["a.example"] }) as unknown as SettingsView;

/** Lets the promise chains of an answered read run; they need microtasks only. */
async function flush(): Promise<void> {
  for (let turn = 0; turn < 10; turn += 1) {
    await Promise.resolve();
  }
}

function open() {
  const fake = stubEngine();
  const dispose = { run: () => undefined as void };
  const proxy = createRoot((stop) => {
    dispose.run = stop;
    return createLiveProxy(fake.api, fake.transport);
  });
  return { ...fake, proxy, dispose: dispose.run };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("the live proxy settings", () => {
  it("has no value until the first read answers, then the proxy keys as the window uses them", async () => {
    const live = open();
    expect(live.proxy()).toBeUndefined();

    live.answers[0]?.succeed(settings("manual", "proxy.example"));
    await flush();

    expect(live.proxy()).toEqual({ mode: "manual", kind: "http", host: "proxy.example", port: 8080, isRemoteDns: true, bypass: ["a.example"] });
  });

  it("follows settings.changed", async () => {
    const live = open();
    live.answers[0]?.succeed(settings("system"));
    await flush();

    live.send("settings.changed", { seq: 4, settings: settings("none") });

    expect(live.proxy()?.mode).toBe("none");
  });

  it("reads again on a resync, and takes every change after it, though the resync a reconnect makes has no sequence number", async () => {
    const live = open();
    live.answers[0]?.succeed(settings("system"));
    await flush();
    live.send("settings.changed", { seq: 40, settings: settings("none") });

    live.send("events.resync", {});
    live.answers[1]?.succeed(settings("manual", "proxy.example"));
    await flush();
    expect(live.proxy()?.mode).toBe("manual");
    live.send("settings.changed", { seq: 3, settings: settings("system") });

    expect(live.proxy()?.mode).toBe("system");
  });

  it("takes a resync's number as the new baseline when it has one", async () => {
    const live = open();
    live.send("settings.changed", { seq: 900, settings: settings("none") });

    live.send("events.resync", { seq: 3 });
    live.answers[1]?.succeed(settings("system"));
    await flush();
    live.send("settings.changed", { seq: 4, settings: settings("manual", "proxy.example") });

    expect(live.proxy()?.mode).toBe("manual");
  });

  it("does not let a read that began before a change overwrite it", async () => {
    const live = open();
    live.send("events.resync", {});

    live.send("settings.changed", { seq: 6, settings: settings("none") });
    live.answers[1]?.succeed(settings("system"));
    await flush();

    expect(live.proxy()?.mode).toBe("none");
  });

  it("ignores a change that is not newer than the last one seen", async () => {
    const live = open();
    live.send("settings.changed", { seq: 9, settings: settings("none") });

    live.send("settings.changed", { seq: 8, settings: settings("system") });
    live.send("settings.changed", { seq: 9, settings: settings("system") });

    expect(live.proxy()?.mode).toBe("none");
  });

  it("reads again after a failed read, on the detail pane's backoff", async () => {
    const live = open();
    live.answers[0]?.fail(new Error("not connected"));
    await flush();
    expect(live.answers).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);
    live.answers[1]?.succeed(settings("none"));
    await flush();

    expect(live.proxy()?.mode).toBe("none");
  });

  it("stops listening and reading when its owner is gone", async () => {
    const live = open();
    live.answers[0]?.fail(new Error("not connected"));
    await flush();

    live.dispose();
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS * 4);

    expect(live.answers).toHaveLength(1);
    expect(live.listening()).toBe(0);
  });
});
