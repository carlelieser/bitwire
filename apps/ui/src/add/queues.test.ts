import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi, type QueueView } from "../engine/rpc.gen";
import { createAddForm } from "./form";
import { createQueues, folderSource, pickQueue } from "./queues";

const INTERNAL = new EngineError({ code: -32603, message: "state store failed: disk I/O error", data: { kind: "internal" } });

const settle = () => new Promise((done) => setTimeout(done));

function queue(id: string, over: Partial<QueueView> = {}): QueueView {
  return { id, name: id, maxActive: 3, isPaused: false, isDefault: false, ...over };
}

function storageWith(saved: Record<string, string> = {}) {
  const data = new Map(Object.entries(saved));
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => void data.set(key, value),
  };
}

function apiWith(queues: QueueView[]) {
  return new EngineApi({ call: (method: string) => (method === "queue.list" ? Promise.resolve({ queues }) : Promise.reject(new Error("unexpected call"))) });
}

describe("pickQueue", () => {
  it("keeps the remembered queue while it exists, else falls back to the default", () => {
    const queues = [queue("q1", { isDefault: true }), queue("q2")];

    expect(pickQueue(queues, "q2")?.id).toBe("q2");
    expect(pickQueue(queues, "gone")?.id).toBe("q1");
    expect(pickQueue(queues, null)?.id).toBe("q1");
  });

  it("prefers a preset queue that exists over the remembered one", () => {
    const queues = [queue("q1", { isDefault: true }), queue("q2"), queue("q3")];

    expect(pickQueue(queues, "q2", "q3")?.id).toBe("q3");
    expect(pickQueue(queues, "q2", "gone")?.id).toBe("q2");
    expect(pickQueue(queues, null, "gone")?.id).toBe("q1");
  });

  it("picks nothing when neither the memory nor a default exists", () => {
    expect(pickQueue([queue("q2")], "gone")).toBeUndefined();
    expect(pickQueue([queue("q2")], null)).toBeUndefined();
  });
});

describe("folderSource", () => {
  it("says what an empty folder will come from", () => {
    expect(folderSource("/tmp/dl", queue("q1", { directory: "/from/queue" }))).toBe("");
    expect(folderSource("   ", queue("q1", { name: "Night", directory: "/from/queue" }))).toBe("From queue Night");
    expect(folderSource("", queue("q1"))).toBe("Default folder");
    expect(folderSource("", undefined)).toBe("Default folder");
  });
});

describe("createQueues", () => {
  const both = [queue("q1", { isDefault: true }), queue("q2")];

  it("loads the queues and opens on the remembered one", async () => {
    const hook = createRoot(() => createQueues(apiWith(both), storageWith({ "add-dialog-queue": "q2" })));
    await settle();

    expect(hook.queues()).toEqual(both);
    expect(hook.selected()?.id).toBe("q2");
    expect(hook.failure()).toBeUndefined();
  });

  it("falls back to the default queue when nothing usable is remembered", async () => {
    const forgot = createRoot(() => createQueues(apiWith(both), storageWith({ "add-dialog-queue": "gone" })));
    await settle();
    expect(forgot.selected()?.id).toBe("q1");

    const blank = createRoot(() => createQueues(apiWith(both), storageWith()));
    await settle();
    expect(blank.selected()?.id).toBe("q1");
  });

  it("opens on a preset queue without remembering it", async () => {
    const store = storageWith({ "add-dialog-queue": "q1" });
    const hook = createRoot(() => createQueues(apiWith(both), store, "q2"));
    await settle();

    expect(hook.selected()?.id).toBe("q2");
    expect(await hook.chosen()).toBe("q2");
    expect(store.getItem("add-dialog-queue")).toBe("q1");
  });

  it("remembers a new pick for the next open", async () => {
    const store = storageWith();
    const first = createRoot(() => createQueues(apiWith(both), store));
    await settle();
    first.select("q2");
    expect(first.selected()?.id).toBe("q2");
    expect(store.getItem("add-dialog-queue")).toBe("q2");

    const second = createRoot(() => createQueues(apiWith(both), store));
    await settle();
    expect(second.selected()?.id).toBe("q2");
  });

  it("says why when the engine refuses", async () => {
    const hook = createRoot(() => createQueues(new EngineApi({ call: () => Promise.reject(INTERNAL) }), storageWith()));
    await settle();

    expect(hook.failure()).toBe("state store failed: disk I/O error");
    expect(hook.selected()).toBeUndefined();
  });
});

describe("submitting before the queues load", () => {
  /** An engine whose `queue.list` answers only when told to. */
  function slowEngine() {
    let resolve!: (result: { queues: QueueView[] }) => void;
    let reject!: (error: Error) => void;
    const pending = new Promise<{ queues: QueueView[] }>((onResolve, onReject) => {
      resolve = onResolve;
      reject = onReject;
    });
    const added: unknown[] = [];
    const call = (method: string, params?: unknown): Promise<unknown> => {
      if (method === "queue.list") {
        return pending;
      }
      if (method === "job.add") {
        added.push(params);
      }
      return Promise.resolve({ jobs: [], skipped: [] });
    };
    return { api: new EngineApi({ call }), list: { resolve, reject }, added };
  }

  function openDialog(api: EngineApi) {
    return createRoot(() => ({
      form: createAddForm(api, "https://a.example/x"),
      queues: createQueues(api, storageWith({ "add-dialog-queue": "q2" })),
    }));
  }

  it("waits for the list, then adds to the remembered queue", async () => {
    const { api, list, added } = slowEngine();
    const { form, queues } = openDialog(api);

    const sent = form.send(false, queues.chosen);
    await settle();
    expect(added).toEqual([]);
    expect(form.canSubmit()).toBe(false);

    list.resolve({ queues: [queue("q1", { isDefault: true }), queue("q2")] });
    await sent;
    expect(added).toEqual([{ inputs: [{ input: "https://a.example/x", key: expect.any(String) }], options: { queue: "q2" }, onDuplicate: "skip" }]);
  });

  it("still adds, to the engine's default queue, when the list fails", async () => {
    const { api, list, added } = slowEngine();
    const { form, queues } = openDialog(api);

    const sent = form.send(false, queues.chosen);
    list.reject(INTERNAL);
    await sent;
    expect(added).toEqual([{ inputs: [{ input: "https://a.example/x", key: expect.any(String) }], options: {}, onDuplicate: "skip" }]);
  });
});
