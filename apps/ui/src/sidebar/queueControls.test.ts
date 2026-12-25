import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type QueueView } from "../engine/rpc.gen";
import { createQueueControls } from "./queueControls";
import { createSidebarState } from "./state";

const nightly: QueueView = { id: "q1", name: "Nightly", maxActive: 2, isPaused: false, isDefault: false };

function storage() {
  const items = new Map<string, string>();
  return { getItem: (key: string) => items.get(key) ?? null, setItem: (key: string, value: string) => void items.set(key, value) };
}

/** Controls over an engine that answers each call with `answer`, recording the calls. */
function controls(answer: (method: string, params: unknown) => Promise<unknown>) {
  const calls: [string, unknown][] = [];
  const api = new EngineApi({ call: (method: string, params?: unknown) => (calls.push([method, params]), answer(method, params)) });
  const notices = new ToastQueue();
  return createRoot(() => {
    const sidebar = createSidebarState(storage());
    return { calls, notices, sidebar, queue: createQueueControls(api, sidebar, notices) };
  });
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("queue controls", () => {
  it("pauses and resumes through the engine", async () => {
    const { calls, queue } = controls(() => Promise.resolve(nightly));
    queue.run("pause", nightly);
    queue.run("resume", { ...nightly, isPaused: true });
    await settle();

    expect(calls).toEqual([
      ["queue.pause", { id: "q1" }],
      ["queue.resume", { id: "q1" }],
    ]);
  });

  it("asks before deleting, and deletes on confirming", async () => {
    const { calls, queue } = controls(() => Promise.resolve(null));
    queue.run("delete", nightly);
    expect(queue.deleting()).toEqual(nightly);
    expect(calls).toEqual([]);

    queue.remove(nightly);
    await settle();
    expect(calls).toEqual([["queue.remove", { id: "q1" }]]);
  });

  it("opens the sheet on Edit", () => {
    const { queue } = controls(() => Promise.resolve(nightly));
    queue.run("edit", nightly);
    expect(queue.editing()).toEqual({ queue: nightly });
  });

  it("names the queue and the reason when the engine refuses", async () => {
    const { notices, queue } = controls(() => Promise.reject(new Error("no queue q1")));
    queue.run("pause", nightly);
    const refusal = await queue.remove(nightly);
    await settle();

    expect(notices.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't pause the queue Nightly: no queue q1"]);
    expect(refusal).toEqual({ text: "Bitwire couldn't delete the queue Nightly: no queue q1", isUnknown: false, canRetry: false });
  });

  it("shows the order the engine answers a move with", async () => {
    const reordered = [{ ...nightly, id: "d", name: "Default", isDefault: true }, nightly];
    const { calls, sidebar, queue } = controls(() => Promise.resolve({ queues: reordered }));
    await queue.move({ id: "q1", to: "bottom" }, "Nightly");

    expect(calls).toEqual([["queue.move", { id: "q1", to: "bottom" }]]);
    expect(sidebar.queues()).toEqual(reordered);
  });

  it("creates a new queue and updates an existing one", async () => {
    const { calls, queue } = controls(() => Promise.resolve(nightly));
    await queue.save(undefined, { name: "Nightly", concurrency: "2", folder: "", limit: { isOn: false, amount: "", unit: "MB" } });
    await queue.save(nightly, { name: "Night", concurrency: "2", folder: "", limit: { isOn: false, amount: "", unit: "MB" } });

    expect(calls).toEqual([
      ["queue.create", { name: "Nightly", maxActive: 2 }],
      ["queue.update", { id: "q1", name: "Night" }],
    ]);
  });

  it("sends the speed limit in bytes per second, and null to remove it", async () => {
    const { calls, queue } = controls(() => Promise.resolve(nightly));
    const draft = { name: "Nightly", concurrency: "2", folder: "", limit: { isOn: true, amount: "5", unit: "MB" as const } };
    await queue.save(undefined, draft);
    await queue.save({ ...nightly, downloadLimit: 5_000_000 }, { ...draft, limit: { ...draft.limit, isOn: false } });

    expect(calls).toEqual([
      ["queue.create", { name: "Nightly", maxActive: 2, downloadLimit: 5_000_000 }],
      ["queue.update", { id: "q1", downloadLimit: null }],
    ]);
  });

  it("sends nothing when the sheet is saved unchanged", async () => {
    const { calls, queue } = controls(() => Promise.resolve(nightly));
    expect(await queue.save(nightly, { name: "Nightly", concurrency: "2", folder: "", limit: { isOn: false, amount: "", unit: "MB" } })).toEqual(nightly);
    expect(calls).toEqual([]);
  });
});
