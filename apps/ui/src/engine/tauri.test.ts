import { describe, expect, it, vi } from "vitest";

import { EngineError, LinkError } from "./errors";
import { TauriTransport } from "./tauri";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => undefined) }));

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
