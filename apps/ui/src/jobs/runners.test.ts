import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { Shell } from "../shell";
import { EngineApi, type JobRemoveParams, type JobState, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { planRemoval } from "./removal";
import { fileRunner, removalRunner, sendMove } from "./runners";
import type { Row } from "./table";

function shellThat(answer: (id: string) => Promise<void>): { shell: Shell; calls: string[] } {
  const calls: string[] = [];
  const record = (kind: string) => (id: string) => {
    calls.push(`${kind} ${id}`);
    return answer(id);
  };
  const shell = { openJobFile: record("open"), revealJobFile: record("reveal") } as unknown as Shell;
  return { shell, calls };
}

describe("fileRunner", () => {
  it("opens and reveals through the shell, one call per job", async () => {
    const { shell, calls } = shellThat(() => Promise.resolve());
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("open", ["a", "b"]);
    await fileRunner(shell, queue)("reveal", ["c"]);

    expect(calls).toEqual(["open a", "open b", "reveal c"]);
    expect(queue.items).toEqual([]);
  });

  it("names the reason when the one file cannot be opened", async () => {
    const { shell } = shellThat(() => Promise.reject(new Error('"a.zip" was moved or deleted.')));
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("open", ["a"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(['Bitwire couldn\'t open the file: "a.zip" was moved or deleted.']);
  });

  it("counts the failures when several files are revealed", async () => {
    const { shell } = shellThat((id) => (id === "b" ? Promise.resolve() : Promise.reject("gone")));
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("reveal", ["a", "b", "c"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't reveal 2 of 3 files: gone"]);
  });
});

function engineThat(answer: (params: JobRemoveParams) => Promise<unknown>): EngineApi {
  const transport = { call: (_method: string, params: JobRemoveParams) => answer(params) } as unknown as EngineTransport;
  return new EngineApi(transport);
}

const removed = (ids: string[], trashed: number) => ({ removedCount: ids.length, ids: ids, trashedCount: trashed, skippedCount: 0 });

const rows = (...states: JobState[]): Row[] => states.map((state, index) => ({ job: { id: `j${index}`, state } as JobView, speed: 0, connections: 0, revision: 0 }));

describe("removalRunner", () => {
  it("removes finished jobs, then says so", async () => {
    const sent: JobRemoveParams[] = [];
    const queue = new ToastQueue();
    const api = engineThat((params) => {
      sent.push(params);
      return Promise.resolve(removed(params.ids ?? [], 2));
    });
    await removalRunner(api, queue)(planRemoval(rows("complete", "complete")), new Set(["trash"]));

    expect(sent).toEqual([{ ids: ["j0", "j1"], deleteData: true, expect: "finished" }]);
    expect(queue.items.map((toast) => toast.message)).toEqual(["Moved 2 files to the Trash."]);
  });

  it("counts only the files that went to the Trash when another download replaced one", async () => {
    const queue = new ToastQueue();
    const two = rows("complete", "complete");
    const replaced: Row[] = [two[0] as Row, { ...(two[1] as Row), job: { ...(two[1] as Row).job, fileReplaced: true } }];
    const api = engineThat((params) => Promise.resolve(removed(params.ids ?? [], 1)));

    await removalRunner(api, queue)(planRemoval(replaced), new Set(["trash"]));

    expect(queue.items.map((toast) => toast.message)).toEqual(["Removed 2 downloads. Moved 1 file to the Trash."]);
  });

  it("shows nothing after cancelling unfinished jobs", async () => {
    const queue = new ToastQueue();
    await removalRunner(engineThat((params) => Promise.resolve(removed(params.ids ?? [], 0))), queue)(planRemoval(rows("active")), new Set(["data"]));

    expect(queue.items).toEqual([]);
  });

  it("says a Cancel's partial data stayed, and offers Undo", async () => {
    const queue = new ToastQueue();
    const kept = (ids: string[]) => ({ ...removed(ids, 0), dataKept: [{ id: "j1", storage: "other" }], dataKeptCount: 1, undo: "u1" });
    await removalRunner(engineThat((params) => Promise.resolve(kept(params.ids ?? []))), queue)(planRemoval(rows("active", "paused")), new Set(["data"]));

    expect(queue.items.map((toast) => toast.message)).toEqual(["Canceled 2 downloads. The partial data of 1 download stayed in its folder."]);
    expect(queue.items[0]?.action?.label).toBe("Undo");
  });

  it("says which files stayed in their folder when they would not go to the Trash", async () => {
    const queue = new ToastQueue();
    const kept = (ids: string[]) => ({ ...removed(ids, 1), dataKept: [{ id: "j1", storage: "other" }], dataKeptCount: 1, undo: "u1" });
    await removalRunner(engineThat((params) => Promise.resolve(kept(params.ids ?? []))), queue)(planRemoval(rows("complete", "complete")), new Set(["trash"]));

    expect(queue.items.map((toast) => toast.message)).toEqual(["Removed 2 downloads. Moved 1 file to the Trash. 1 file stayed in its folder."]);
    expect(queue.items[0]?.action?.label).toBe("Undo");
  });

  it("says how many files stayed in their folders when none went to the Trash", async () => {
    const queue = new ToastQueue();
    const keptAll = (ids: string[]) => ({ ...removed(ids, 0), dataKept: ids.map((id) => ({ id, storage: "other" })), dataKeptCount: ids.length, undo: "u1" });
    await removalRunner(engineThat((params) => Promise.resolve(keptAll(params.ids ?? []))), queue)(planRemoval(rows("complete", "complete")), new Set(["trash"]));

    expect(queue.items.map((toast) => toast.message)).toEqual(["Removed 2 downloads. 2 files stayed in their folders."]);
  });

  it("names the downloads whose partial data stayed in their folders", async () => {
    const queue = new ToastQueue();
    const keptAll = (ids: string[]) => ({ ...removed(ids, 0), dataKept: ids.map((id) => ({ id, storage: "other" })), dataKeptCount: ids.length, undo: "u1" });
    await removalRunner(engineThat((params) => Promise.resolve(keptAll(params.ids ?? []))), queue)(planRemoval(rows("active", "paused")), new Set(["data"]));

    expect(queue.items.map((toast) => toast.message)).toEqual(["Canceled 2 downloads. The partial data of 2 downloads stayed in their folders."]);
  });

  it("answers the reason when the engine refuses, for the question to show, and shows no toast", async () => {
    const queue = new ToastQueue();
    const refusal = await removalRunner(engineThat(() => Promise.reject(new Error("no such job"))), queue)(planRemoval(rows("active", "paused")), new Set());

    expect(refusal).toBe("Bitwire couldn't cancel 2 downloads: no such job");
    expect(queue.items).toEqual([]);
  });
});

describe("sendMove", () => {
  function api(answer: () => Promise<unknown>) {
    const calls: unknown[][] = [];
    const transport = { call: (...args: unknown[]) => (calls.push(args), answer()) } as unknown as EngineTransport;
    return { api: new EngineApi(transport), calls };
  }

  it("sends job.move as given", async () => {
    const { api: engine, calls } = api(() => Promise.resolve({ jobs: [], changedCount: 2, skippedCount: 0 }));
    const queue = new ToastQueue();
    await sendMove(engine, { ids: ["a", "b"], before: "c" }, { queue });

    expect(calls).toEqual([["job.move", { ids: ["a", "b"], before: "c" }]]);
    expect(queue.items).toEqual([]);
  });

  it("says what could not be moved and why", async () => {
    const { api: engine } = api(() => Promise.reject(new Error("no job a")));
    const queue = new ToastQueue();
    await sendMove(engine, { ids: ["a"], to: "bottom" }, { queue });
    await sendMove(engine, { ids: ["a", "b"], to: "bottom" }, { queue });

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't move the download: no job a", "Bitwire couldn't move 2 downloads: no job a"]);
  });
});
