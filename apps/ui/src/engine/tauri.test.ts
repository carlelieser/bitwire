import { describe, expect, it, vi } from "vitest";

import { EngineError, LinkError } from "./errors";
import { TauriTransport } from "./tauri";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
const heard = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    heard.set(name, handler);
    return Promise.resolve(() => undefined);
  },
}));

describe("TauriTransport.call", () => {
  it("rejects with the engine's error, its code, message, and data unchanged", async () => {
    const error = { code: 1104, message: "retry.base is longer than retry.cap", data: { kind: "invalid_input", added: [1] } };
    invoke.mockRejectedValueOnce({ kind: "engine", error });

    const refused = new TauriTransport().call("settings.patch", { "retry.base": "1h" });

    await expect(refused).rejects.toBeInstanceOf(EngineError);
    await expect(refused).rejects.toMatchObject({ code: 1104, message: error.message, data: error.data });
    expect(invoke).toHaveBeenCalledWith("engine_call", { method: "settings.patch", params: { "retry.base": "1h" } });
  });

  it("rejects with a link error when the shell has no engine to ask", async () => {
    invoke.mockRejectedValueOnce({ kind: "notConnected" });

    await expect(new TauriTransport().call("job.list")).rejects.toEqual(new LinkError({ kind: "notConnected" }));
  });
});

describe("TauriTransport.listen", () => {
  const info = { engine: "0", apiVersion: 1, dataDir: "/data" };

  it("passes the engine's events on, and adds a resync when the engine connects anew", () => {
    const received: string[] = [];
    new TauriTransport().listen((notification) => received.push(notification.method));

    heard.get("engine-event")?.({ payload: { method: "job.added", params: {} } });
    heard.get("engine-state")?.({ payload: { kind: "restarting" } });
    expect(received).toEqual(["job.added"]);

    heard.get("engine-state")?.({ payload: { kind: "connected", info } });
    expect(received).toEqual(["job.added", "events.resync"]);
  });
});
