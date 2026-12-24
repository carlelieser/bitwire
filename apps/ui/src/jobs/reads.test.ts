import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SidebarState } from "../sidebar/state";
import { ALL, type View } from "../sidebar/views";
import { resumeAllRunner } from "./failure";
import { urlCopier } from "./hooks";
import { createReveal } from "./reveal";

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

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("Copy URL", () => {
  it("reads the jobs by id and copies their URLs, one per line", async () => {
    const { api, calls } = engine([job("a"), job("b")]);
    const copied: string[] = [];

    await urlCopier(api, (text) => Promise.resolve(void copied.push(text)), new ToastQueue())(["b", "gone", "a"]);

    expect(calls).toEqual([{ method: "job.list", params: { ids: ["b", "gone", "a"], limit: 1000 } }]);
    expect(copied).toEqual(["https://x.test/b\nhttps://x.test/a"]);
  });

  it("says so in a toast, and copies nothing, when every job is gone", async () => {
    const { api } = engine([]);
    const queue = new ToastQueue();
    const copied: string[] = [];

    await urlCopier(api, (text) => Promise.resolve(void copied.push(text)), queue)(["a", "b"]);

    expect(copied).toEqual([]);
    expect(queue.items.map((toast) => toast.message)).toEqual(["The selected downloads were removed, so there's nothing to copy."]);
  });

  it("says why when the read fails", async () => {
    const { api } = engine([], "engine busy");
    const queue = new ToastQueue();

    await urlCopier(api, () => Promise.resolve(), queue)(["a"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't copy the URL of the download: engine busy"]);
  });
});

describe("Resume all", () => {
  it("resumes the paused downloads by filter, without reading any", async () => {
    const { api, calls } = engine([]);

    resumeAllRunner(api, new ToastQueue())();
    await settled();

    expect(calls).toEqual([{ method: "job.resume", params: { filter: { state: "paused" } } }]);
  });

  it("says why when the engine refuses", async () => {
    const { api } = engine([], "no disk");
    const queue = new ToastQueue();

    resumeAllRunner(api, queue)();
    await settled();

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

    expect(calls).toEqual([{ method: "job.list", params: { ids: ["a", "gone"], limit: 1000 } }]);
    expect(reveal.ids()).toEqual(["a"]);
    expect(selected).toEqual([ALL]);
  });

  it("reads one named job by id", async () => {
    const { api, calls } = engine([job("a", "u", "complete")]);
    const reveal = createRoot(() => createReveal(sidebar([]), api, new ToastQueue()));

    await reveal.showId("a");

    expect(calls.map((call) => call.params)).toEqual([{ ids: ["a"], limit: 1000 }]);
    expect(reveal.ids()).toEqual(["a"]);
  });
});
