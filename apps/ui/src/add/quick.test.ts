import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineError } from "../engine/errors";
import { EngineApi, type JobView, type QueueView } from "../engine/rpc.gen";
import { QUEUE_KEY } from "./queues";
import { createAddSession } from "./session";
import { routeToAdd, singleLink } from "./quick";

const LINK = "https://a.example/big.iso";

function job(id: string, name: string): JobView {
  return { id, queue: "q1", name, input: LINK, state: "queued", completedBytes: 0, createdAt: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename" };
}

function queue(id: string, isDefault = false): QueueView {
  return { id, name: id, maxActive: 3, isPaused: false, isDefault };
}

/** An engine that answers the calls quick add makes, recording each. */
function engine(fail?: string, existing?: JobView) {
  const calls: [string, unknown][] = [];
  const api = new EngineApi({
    call: (method: string, params?: unknown) => {
      calls.push([method, params]);
      if (fail === method) {
        return Promise.reject(new EngineError({ code: -32603, message: `${method} failed`, data: { kind: "internal" } }));
      }
      const answers: Record<string, unknown> = {
        "job.checkDuplicates": { duplicates: [existing === undefined ? { kind: "fresh" } : { kind: "existing", job: existing.id, state: existing.state }] },
        "queue.list": { queues: [queue("q1", true), queue("q2")] },
        "job.add": { jobs: [job("j1", "big.iso")] },
        "job.remove": { removedCount: 1, ids: ["j1"], trashedCount: 0, skippedCount: 0 },
      };
      return Promise.resolve(answers[method]);
    },
  });
  return { api, calls };
}

function setup(over: { isSkipping?: boolean; existing?: JobView; fail?: string; remembered?: string } = {}) {
  const { api, calls } = engine(over.fail, over.existing);
  const session = createAddSession();
  const toasts = new ToastQueue();
  const storage = { getItem: (key: string) => (key === QUEUE_KEY ? (over.remembered ?? null) : null) };
  const route = routeToAdd({ api, session, toasts, storage, isSkipping: () => over.isSkipping ?? true });
  return { route, calls, session, toasts };
}

describe("singleLink", () => {
  it("is the link when the text holds only that", () => {
    expect(singleLink(` ${LINK} \n`)).toBe(LINK);
  });

  it("is nothing for several links, a line that is no link, or nothing", () => {
    expect(singleLink(`${LINK}\nhttps://a.example/two.iso`)).toBeUndefined();
    expect(singleLink(`${LINK}\nnot a link`)).toBeUndefined();
    expect(singleLink("  ")).toBeUndefined();
  });
});

describe("routing a paste or a drop", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("adds one new link in the remembered queue and confirms with a toast", async () => {
    const { route, calls, session, toasts } = setup({ remembered: "q2" });

    await route(LINK);

    expect(calls.at(-1)).toEqual(["job.add", { inputs: [LINK], options: { queue: "q2" }, onDuplicate: "skip" }]);
    expect(session.isOpen()).toBe(false);
    expect(toasts.items.map((toast) => [toast.message, toast.action?.label])).toEqual([["Added big.iso", "Undo"]]);
  });

  it("removes the job when the toast's Undo is chosen", async () => {
    const { route, calls, toasts } = setup();
    await route(LINK);

    toasts.items[0]?.action?.onClick();

    expect(calls.at(-1)).toEqual(["job.remove", { ids: ["j1"] }]);
  });

  it("opens the dialog with the text when skipping is off", async () => {
    const { route, calls, session } = setup({ isSkipping: false });

    await route(LINK);

    expect(session.initial()).toBe(LINK);
    expect(calls).toEqual([]);
  });

  it("opens the dialog for several links, which need choosing among", async () => {
    const { route, calls, session } = setup();

    await route(`${LINK}\nhttps://a.example/two.iso`);

    expect(session.initial()).toBe(`${LINK}\nhttps://a.example/two.iso`);
    expect(calls).toEqual([]);
  });

  it("opens the dialog for a link that is already a job, which only the dialog can ask about", async () => {
    const { route, calls, session } = setup({ existing: job("j0", "big.iso") });

    await route(LINK);

    expect(session.initial()).toBe(LINK);
    expect(calls.some(([method]) => method === "job.add")).toBe(false);
  });

  it("opens the dialog when the engine refuses, so the reason shows", async () => {
    const { route, session, toasts } = setup({ fail: "job.add" });

    await route(LINK);

    expect(session.initial()).toBe(LINK);
    expect(toasts.items).toEqual([]);
  });

  it("adds to the open dialog instead of adding behind it", async () => {
    const { route, calls, session } = setup();
    session.open("");

    await route(LINK);

    expect(session.arrival()?.text).toBe(LINK);
    expect(calls).toEqual([]);
  });
});
