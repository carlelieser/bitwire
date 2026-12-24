import { describe, expect, it } from "vitest";

import { EngineApi, type JobState, type JobView } from "../engine/rpc.gen";
import { ToastQueue } from "../components/toasts";
import type { EngineTransport } from "../engine/transport";
import { actionRunner, createRedownload } from "./hooks";
import { redownloadDialog } from "./redownload";
import type { Shell } from "../shell";

function row(id: string, completedBytes: number): JobView {
  return { id, name: `${id}.zip`, state: "failed" as JobState, completedBytes } as JobView;
}

describe("redownloadDialog", () => {
  it("names the job and the bytes that will be discarded", () => {
    expect(redownloadDialog([row("a", 2_000_000)], 1000)).toEqual({
      title: "Download a.zip again?",
      body: "The 2.0 MB already downloaded will be discarded.",
      keep: "Keep",
      confirm: "Download again",
    });
  });

  it("counts the downloads and adds up their bytes for several jobs", () => {
    const dialog = redownloadDialog([row("a", 1_000_000), row("b", 2_000_000)], 1000);

    expect(dialog.title).toBe("Download 2 downloads again?");
    expect(dialog.body).toBe("The 3.0 MB already downloaded will be discarded.");
  });
});

function setup() {
  const calls: { method: string; params: unknown }[] = [];
  const jobs = [row("a", 5), row("b", 7)];
  const transport = {
    call: (method: string, params: { ids?: string[] }) => (calls.push({ method, params }), Promise.resolve({ jobs: method === "job.list" ? jobs.filter((job) => params.ids?.includes(job.id)) : [] })),
  } as unknown as EngineTransport;
  return { api: new EngineApi(transport), calls };
}

describe("the re-download question", () => {
  it("reads the jobs by id when asked and restarts only when confirmed", async () => {
    const { api, calls } = setup();
    const redownload = createRedownload(api);
    await redownload.ask(["a", "b"]);

    expect(redownload.jobs()?.map((job) => job.id)).toEqual(["a", "b"]);
    expect(calls).toEqual([{ method: "job.list", params: { ids: ["a", "b"], limit: 1000 } }]);

    redownload.confirm(redownload.jobs() ?? []);
    expect(calls[1]).toEqual({ method: "job.retry", params: { ids: ["a", "b"], isRestart: true } });
  });

  it("leaves out a job gone since it was selected and asks about the rest", async () => {
    const { api } = setup();
    const redownload = createRedownload(api);
    await redownload.ask(["a", "gone", "b"]);

    expect(redownload.jobs()?.map((job) => job.id)).toEqual(["a", "b"]);
  });

  it("says so in a toast, and asks nothing, when every job is gone", async () => {
    const { api } = setup();
    const queue = new ToastQueue();
    const redownload = createRedownload(api, queue);
    await redownload.ask(["gone"]);

    expect(redownload.jobs()).toBeNull();
    expect(queue.items.map((toast) => toast.message)).toEqual(["The selected downloads were removed, so there's nothing to download again."]);
  });

  it("sends nothing when it is dismissed", async () => {
    const { api, calls } = setup();
    const redownload = createRedownload(api);
    await redownload.ask(["a"]);
    redownload.close();

    expect(redownload.jobs()).toBeNull();
    expect(calls.map((call) => call.method)).toEqual(["job.list"]);
  });

  it("asks for every entry point that runs the restart action, and leaves retry alone", () => {
    const { api, calls } = setup();
    const asked: string[][] = [];
    const run = actionRunner(api, {} as Shell, { remove: () => undefined, redownload: (ids) => asked.push(ids), edit: () => undefined, addChecksum: () => undefined, copy: () => undefined });
    run("restart", ["a"]);
    run("retry", ["b"]);

    expect(asked).toEqual([["a"]]);
    expect(calls.map((call) => call.params)).toEqual([{ ids: ["b"] }]);
  });
});
