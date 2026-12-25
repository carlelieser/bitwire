// A failed stop keeps the engine and its session; any other failed restart is Start failed (#433).

import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { plain } from "../i18n";
import { createConnection } from "./session";
import type { EngineInfo, EngineTransport } from "./transport";

const INFO = { engine: "0.1.0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 } as unknown as EngineInfo;

async function restartRefusedWith(refusal: unknown) {
  const transport = {
    watch: () => () => undefined,
    connect: () => Promise.resolve(INFO),
    restart: () => Promise.reject(refusal),
  } as unknown as EngineTransport;
  const queue = new ToastQueue();
  const engine = createRoot(() => createConnection(transport, queue));
  await Promise.resolve();
  engine.restart();
  for (let turn = 0; turn < 3; turn += 1) {
    await Promise.resolve();
  }
  return { kind: engine.connection().kind, toasts: queue.items.map((toast) => plain(toast.message)) };
}

describe("a restart that failed", () => {
  it("whose stop failed leaves the window connected and says the engine still runs", async () => {
    const refused = await restartRefusedWith({ cause: "The engine didn't stop in time.", reason: "notStopped" });

    expect(refused).toEqual({ kind: "connected", toasts: ["Bitwire couldn't restart the engine: The engine didn't stop in time. It's still running."] });
  });

  it("for any other reason leaves Start failed to the shell, with no toast", async () => {
    const refused = await restartRefusedWith({ kind: "failed", cause: "The engine couldn't start.", reason: "other", generation: 1 });

    expect(refused).toEqual({ kind: "connected", toasts: [] });
  });
});
