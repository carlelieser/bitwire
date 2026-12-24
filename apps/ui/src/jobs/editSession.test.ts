import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobListParams, type JobView, type ListResult } from "../engine/rpc.gen";
import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { createEdit } from "./editSession";

const job = (id: string, name = `${id}.iso`) => ({ id, name, state: "paused" }) as JobView;

/** An engine whose reads wait to be answered, and events that can be sent. */
function setup(existing: JobView[]) {
  const reads: { ids: string[]; answer: (jobs: JobView[]) => void }[] = [];
  const api = {
    jobList: (params: { ids?: string[] } = {}) =>
      new Promise<ListResult>((resolve) => reads.push({ ids: params.ids ?? [], answer: (jobs) => resolve({ jobs }) })),
  };
  const listeners = new Set<(notification: EngineNotification) => void>();
  const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) };
  const queue = new ToastQueue();
  const edit = createRoot(() => createEdit(api, transport, queue));
  const send = (method: string, params: unknown) => listeners.forEach((listener) => listener({ method, params }));
  const answer = (index: number) => reads[index]?.answer(existing.filter((one) => reads[index]?.ids.includes(one.id)));
  return { edit, reads, send, answer, queue };
}

describe("the edit sheet's jobs", () => {
  it("are read by id when the sheet is asked for, leaving out one that is gone", async () => {
    const { edit, reads, answer } = setup([job("a"), job("b")]);
    const asked = edit.ask(["a", "gone", "b"]);
    answer(0);
    await asked;

    expect(reads[0]?.ids).toEqual(["a", "gone", "b"]);
    expect(edit.jobs()?.map((one) => one.id)).toEqual(["a", "b"]);
  });

  it("open on Checksum for Add checksum and on Name for Edit", async () => {
    const { edit, answer } = setup([job("a")]);
    const first = edit.askChecksum(["a"]);
    answer(0);
    await first;
    expect(edit.focus()).toBe("checksum");

    edit.close();
    const second = edit.ask(["a"]);
    answer(1);
    await second;
    expect(edit.focus()).toBe("name");
  });

  it("say so in a toast, and open nothing, when every job is gone", async () => {
    const { edit, answer, queue } = setup([]);
    const asked = edit.ask(["x"]);
    answer(0);
    await asked;

    expect(edit.jobs()).toBeNull();
    expect(queue.items.map((toast) => toast.message)).toEqual(["The selected downloads were removed, so there's nothing to edit."]);
  });

  it("never show the answer to an older ask", async () => {
    const { edit, answer } = setup([job("a"), job("b")]);
    const older = edit.ask(["a"]);
    const newer = edit.ask(["b"]);
    answer(1);
    await newer;
    answer(0);
    await older;

    expect(edit.jobs()?.map((one) => one.id)).toEqual(["b"]);
  });

  it("follow the engine's events, and name a job removed, which stays as last seen", async () => {
    const { edit, answer, send } = setup([job("a"), job("b")]);
    const asked = edit.ask(["a", "b"]);
    answer(0);
    await asked;

    send("job.updated", { job: job("a", "renamed.iso") });
    send("job.updated", { job: job("other") });
    send("job.removed", { id: "b" });

    expect(edit.jobs()?.map((one) => one.name)).toEqual(["renamed.iso", "b.iso"]);
    expect(edit.gone()).toEqual(["b"]);
    edit.close();
    expect([edit.jobs(), edit.gone()]).toEqual([null, []]);
  });

  it("read the jobs again after a resync, and name one that is gone by then", async () => {
    const { edit, answer, send, reads } = setup([job("a")]);
    const asked = edit.ask(["a", "b"]);
    reads[0]?.answer([job("a"), job("b")]);
    await asked;

    send("events.resync", {});
    answer(1);
    await edit.settled();

    expect(reads[1]?.ids).toEqual(["a", "b"]);
    expect(edit.gone()).toEqual(["b"]);
  });

  it("read again after the first answer when a resync came while it was out", async () => {
    const answers = [[job("a"), job("b")], [job("a")]];
    const reads: string[][] = [];
    const listeners = new Set<(notification: EngineNotification) => void>();
    const api = {
      jobList: (params: { ids?: string[] } = {}): Promise<ListResult> => {
        reads.push(params.ids ?? []);
        if (reads.length === 1) {
          listeners.forEach((listener) => listener({ method: "events.resync", params: {} }));
        }
        return Promise.resolve({ jobs: answers[reads.length - 1] ?? [] });
      },
    };
    const transport = { listen: (listener: (notification: EngineNotification) => void) => (listeners.add(listener), () => void listeners.delete(listener)) };
    const edit = createRoot(() => createEdit(api, transport, new ToastQueue()));

    await edit.ask(["a", "b"]);

    expect(reads).toEqual([["a", "b"], ["a", "b"]]);
    expect(edit.gone()).toEqual(["b"]);
  });

  it("drop the answer of a read that was out when the sheet was closed", async () => {
    const { edit, answer, queue } = setup([job("a")]);
    const asked = edit.ask(["a"]);
    edit.close();
    answer(0);
    await asked;

    expect([edit.jobs(), queue.items]).toEqual([null, []]);
  });
});

describe("the edit sheet's jobs over a reconnect", () => {
  it("are read again when the engine connects anew", async () => {
    const engine = new FakeEngine(SCENARIOS.all, 1_800_000_000);
    const transport = new FakeTransport(engine, SCENARIOS.all.connection);
    await transport.connect();
    const api = new EngineApi(transport);
    const id = (await api.jobList({ limit: 1 })).jobs[0]?.id ?? "";
    const reads: unknown[] = [];
    const watched = { jobList: (params: JobListParams = {}) => (reads.push(params), api.jobList(params)) };
    const edit = createRoot(() => createEdit(watched, transport, new ToastQueue()));
    await edit.ask([id]);
    expect(reads).toHaveLength(1);

    await transport.restart();
    await edit.settled();

    expect(reads).toHaveLength(2);
    expect(reads[1]).toMatchObject({ ids: [id] });
  });
});
