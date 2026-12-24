import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SidebarState } from "../sidebar/state";
import { ALL, type View } from "../sidebar/views";
import { resumeAllRunner } from "./failure";
import { urlCopier } from "./hooks";
import { createJobReader } from "./reader";
import { createReveal } from "./reveal";
import { fileReader } from "./runners";
import { JobTable } from "./table";
import type { Shell } from "../shell";

const job = (id: string, input = `https://x.test/${id}`, state = "paused") => ({ id, input, state, queue: "q", category: "c" }) as JobView;

function engine(existing: JobView[], failure?: string) {
  const calls: { method: string; params: unknown }[] = [];
  const transport = {
    call: (method: string, params: { ids?: string[] }) => {
      calls.push({ method, params });
      if (failure !== undefined) {
        return Promise.reject(new Error(failure));
      }
      return Promise.resolve({ jobs: existing.filter((one) => params.ids?.includes(one.id)), changedCount: 2 });
    },
  } as unknown as EngineTransport;
  return { api: new EngineApi(transport), calls };
}

/** An engine whose reads wait to be answered. */
function gated() {
  const reads: ((jobs: JobView[]) => void)[] = [];
  const transport = { call: () => new Promise((resolve) => reads.push((jobs) => resolve({ jobs }))) } as unknown as EngineTransport;
  return { api: new EngineApi(transport), answer: (index: number, jobs: JobView[]) => reads[index]?.(jobs) };
}

const tableOf = (...held: JobView[]) => {
  const table = new JobTable();
  table.load(held);
  return table;
};

describe("Copy URL", () => {
  it("reads the jobs by id and copies their URLs, one per line", async () => {
    const { api, calls } = engine([job("a"), job("b")]);
    const copied: string[] = [];
    const reader = createJobReader(api, tableOf(), () => false);

    await urlCopier(reader, (text) => Promise.resolve(void copied.push(text)), new ToastQueue())(["b", "gone", "a"]);

    expect(calls).toEqual([{ method: "job.list", params: { ids: ["b", "gone", "a"], limit: 250 } }]);
    expect(copied).toEqual(["https://x.test/b\nhttps://x.test/a"]);
  });

  it("says so in a toast, and copies nothing, when every job is gone", async () => {
    const { api } = engine([]);
    const queue = new ToastQueue();
    const copied: string[] = [];

    await urlCopier(createJobReader(api, tableOf(), () => false), (text) => Promise.resolve(void copied.push(text)), queue)(["a", "b"]);

    expect(copied).toEqual([]);
    expect(queue.items.map((toast) => toast.message)).toEqual(["The selected downloads were removed, so there's nothing to copy."]);
  });

  it("says why when the read fails", async () => {
    const { api } = engine([], "engine busy");
    const queue = new ToastQueue();

    await urlCopier(createJobReader(api, tableOf(), () => false), () => Promise.resolve(), queue)(["a"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't copy the URL of the download: engine busy"]);
  });

  it("copies the jobs the window holds, with no engine call, while disconnected, leaving out one it does not hold", async () => {
    const { api, calls } = engine([job("a"), job("b")]);
    const copied: string[] = [];
    const reader = createJobReader(api, tableOf(job("a"), job("c")), () => true);

    await urlCopier(reader, (text, what) => Promise.resolve(void copied.push(`${what}: ${text}`)), new ToastQueue())(["a", "b", "c"]);

    expect(calls).toEqual([]);
    expect(copied).toEqual(["2 URLs: https://x.test/a\nhttps://x.test/c"]);
  });
});

describe("Open and Reveal while disconnected", () => {
  it.each([["open"], ["reveal"]] as const)("%s the files of the jobs the window holds, with no engine call, leaving out one it does not hold", async (action) => {
    const { api, calls } = engine([job("a"), job("b")]);
    const done: string[] = [];
    const shell = { openJobFile: (id: string) => Promise.resolve(void done.push(`open ${id}`)), revealJobFile: (id: string) => Promise.resolve(void done.push(`reveal ${id}`)) } as unknown as Shell;
    const run = fileReader(createJobReader(api, tableOf(job("a")), () => true), shell, new ToastQueue());

    await run(action, ["a", "b"]);

    expect(calls).toEqual([]);
    expect(done).toEqual([`${action} a`]);
  });

  it("asks the engine which jobs exist while connected, ids only", async () => {
    const { api, calls } = engine([]);

    await createJobReader(api, tableOf(job("a")), () => false).existing(["a"]);

    expect(calls[0]).toEqual({ method: "job.list", params: { ids: ["a"], fields: "ids", limit: 1000 } });
  });
});

describe("Resume all", () => {
  it("resumes the paused downloads by filter, without reading any", async () => {
    const { api, calls } = engine([]);

    await resumeAllRunner(api, new ToastQueue())();

    expect(calls).toEqual([{ method: "job.resume", params: { filter: { state: "paused" } } }]);
  });

  it("says why when the engine refuses", async () => {
    const { api } = engine([], "no disk");
    const queue = new ToastQueue();

    await resumeAllRunner(api, queue)();

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't resume the downloads: no disk"]);
  });
});

describe("showing the jobs the shell names", () => {
  const sidebar = (selected: View[]) => ({ view: () => ({ kind: "state", state: "completed" }) as View, select: (view: View) => selected.push(view) }) as unknown as SidebarState;

  it("reads them by id, opens All when the view hides them, and leaves out a gone one", async () => {
    const { api, calls } = engine([job("a")]);
    const selected: View[] = [];
    const reveal = createRoot(() => createReveal(sidebar(selected), api, new ToastQueue()));

    await reveal.showIds(["a", "gone"]);

    expect(calls).toEqual([{ method: "job.list", params: { ids: ["a", "gone"], limit: 250 } }]);
    expect(reveal.ids()).toEqual(["a"]);
    expect(selected).toEqual([ALL]);
  });

  it("reads one named job by id", async () => {
    const { api, calls } = engine([job("a", "u", "complete")]);
    const reveal = createRoot(() => createReveal(sidebar([]), api, new ToastQueue()));

    await reveal.showId("a");

    expect(calls.map((call) => call.params)).toEqual([{ ids: ["a"], limit: 250 }]);
    expect(reveal.ids()).toEqual(["a"]);
  });

  it("shows only the newest when an older read answers last", async () => {
    const { api, answer } = gated();
    const reveal = createRoot(() => createReveal(sidebar([]), api, new ToastQueue()));
    const older = reveal.showId("a");
    const newer = reveal.showId("b");
    answer(1, [job("b")]);
    await newer;
    answer(0, [job("a")]);
    await older;

    expect(reveal.ids()).toEqual(["b"]);
  });

  it("shows nothing from a read that was out when the engine returned jobs to show", async () => {
    const { api, answer } = gated();
    const reveal = createRoot(() => createReveal(sidebar([]), api, new ToastQueue()));
    const named = reveal.showId("a");
    reveal.showJobs([job("b")]);
    answer(0, [job("a")]);
    await named;

    expect(reveal.ids()).toEqual(["b"]);
  });
});
