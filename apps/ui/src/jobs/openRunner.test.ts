import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { JobView, ListResult } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { OVER_CAP_TEXT } from "./byId";
import { fileReader } from "./runners";

function setup(existing: string[]) {
  const reads: unknown[] = [];
  const opened: string[] = [];
  const api = {
    jobList: (params: { ids?: string[] } = {}): Promise<ListResult> => {
      reads.push(params);
      return Promise.resolve({ jobs: (params.ids ?? []).filter((id) => existing.includes(id)).map((id) => ({ id }) as JobView) });
    },
  };
  const shell = { openJobFile: (id: string) => Promise.resolve(void opened.push(`open ${id}`)), revealJobFile: (id: string) => Promise.resolve(void opened.push(`reveal ${id}`)) } as unknown as Shell;
  const queue = new ToastQueue();
  return { run: fileReader(api, shell, queue), reads, opened, queue };
}

describe("Open and Reveal", () => {
  it("read the jobs by id and act on those that are left", async () => {
    const { run, reads, opened, queue } = setup(["a", "c"]);

    await run("open", ["a", "gone", "c"]);

    expect(reads).toEqual([{ ids: ["a", "gone", "c"], limit: 1000 }]);
    expect(opened).toEqual(["open a", "open c"]);
    expect(queue.items).toEqual([]);
  });

  it.each([["open"], ["reveal"]] as const)("say so in a toast, and do nothing, when every job is gone: %s", async (action) => {
    const { run, opened, queue } = setup([]);

    await run(action, ["a", "b"]);

    expect(opened).toEqual([]);
    expect(queue.items.map((toast) => toast.message)).toEqual([`The selected downloads were removed, so there's nothing to ${action}.`]);
  });

  it("say the selection is too large for more than 1,000 jobs, and read nothing", async () => {
    const { run, reads, queue } = setup([]);

    await run("reveal", Array.from({ length: 1001 }, (_, index) => `j${index}`));

    expect(reads).toEqual([]);
    expect(queue.items.map((toast) => toast.message)).toEqual([OVER_CAP_TEXT]);
  });
});
