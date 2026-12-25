import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { commandRunner } from "./failure";

function engineThat(answer: () => Promise<unknown>): EngineApi {
  const transport: EngineTransport = {
    connect: () => Promise.resolve({ engine: "0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 }),
    restart: () => Promise.resolve({ engine: "0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 }),
    watch: () => () => undefined,
    listen: () => () => undefined,
    call: answer,
    generation: () => 1,
  };
  return new EngineApi(transport);
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("commandRunner", () => {
  it("shows a toast naming the command and the engine's reason when it fails", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(() => Promise.reject(new Error("no such job"))), queue)("pause", ["j1"]);
    await settled();

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't pause the download: no such job"]);
  });

  it("counts the downloads when several fail", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(() => Promise.reject("engine busy")), queue)("resume", ["a", "b", "c"]);
    await settled();

    expect(queue.items[0]?.message).toBe("Bitwire couldn't resume 3 downloads: engine busy");
  });

  it("shows nothing when the command succeeds", async () => {
    const queue = new ToastQueue();
    commandRunner(engineThat(() => Promise.resolve({ jobs: [], changedCount: 1, skippedCount: 0 })), queue)("retry", ["a"]);
    await settled();

    expect(queue.items).toEqual([]);
  });
});
