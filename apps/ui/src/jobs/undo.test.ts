import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineError } from "../engine/errors";
import { EngineApi, type JobRemoveParams, type JobRestoreParams } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { planRemoval } from "./removal";
import { removalRunner } from "./runners";
import { notBroughtBack } from "./undo";
import type { Row } from "./table";
import type { JobView } from "../engine/rpc.gen";

interface Calls {
  removed: JobRemoveParams[];
  restored: JobRestoreParams[];
}

function engine(restore: (params: JobRestoreParams) => Promise<unknown>): { api: EngineApi; calls: Calls } {
  const calls: Calls = { removed: [], restored: [] };
  const call = (method: string, params: never) => {
    if (method === "job.remove") {
      calls.removed.push(params);
      return Promise.resolve({ removedCount: 1, ids: ["j0"], trashedCount: 1, skippedCount: 0, undo: "u1" });
    }
    calls.restored.push(params);
    return restore(params);
  };
  return { api: new EngineApi({ call } as unknown as EngineTransport), calls };
}

const finished: Row[] = [{ job: { id: "j0", state: "complete" } as JobView, speed: 0, connections: 0, revision: 0 }];

async function removedThenUndone(api: EngineApi, queue: ToastQueue): Promise<void> {
  await removalRunner(api, queue)(planRemoval(finished), new Set(["trash"]));
  const undo = queue.items[0]?.action;
  expect(undo?.label).toBe("Undo");
  undo?.onClick();
  await Promise.resolve();
  await Promise.resolve();
}

describe("Undo on the removal toast", () => {
  it("asks the engine for that removal back", async () => {
    const { api, calls } = engine(() => Promise.resolve({ jobs: [], restoredCount: 1, filesNotRestored: [], filesNotRestoredCount: 0 }));
    const queue = new ToastQueue();
    await removedThenUndone(api, queue);

    expect(calls.restored).toEqual([{ undo: "u1" }]);
    expect(queue.items.map((toast) => toast.message)).toEqual(["Moved 1 file to the Trash."]);
  });

  it("says how many files did not come back", async () => {
    const { api } = engine(() => Promise.resolve({ jobs: [], restoredCount: 2, filesNotRestored: ["j0", "j1"], filesNotRestoredCount: 2 }));
    const queue = new ToastQueue();
    await removedThenUndone(api, queue);

    expect(queue.items.map((toast) => toast.message)).toContain("Bitwire couldn't bring back 2 files from the Trash.");
  });

  it("counts the files that did not come back past the ids it lists", async () => {
    const { api } = engine(() => Promise.resolve({ jobs: [], filesNotRestored: ["j0"], filesNotRestoredCount: 3 }));
    const queue = new ToastQueue();
    await removedThenUndone(api, queue);

    expect(queue.items.map((toast) => toast.message)).toContain("Bitwire couldn't bring back 3 files from the Trash.");
  });

  it("names the reason when the removal is final already", async () => {
    const { api } = engine(() => Promise.reject(new EngineError({ code: 1101, message: "that removal is final now", data: { kind: "not_found" } })));
    const queue = new ToastQueue();
    await removedThenUndone(api, queue);

    expect(queue.items.map((toast) => toast.message)).toContain("Bitwire couldn't undo: that removal is final now");
  });

  it("offers nothing when the engine cannot take the removal back", async () => {
    const call = () => Promise.resolve({ removedCount: 1, ids: ["j0"], trashedCount: 1, skippedCount: 0 });
    const queue = new ToastQueue();
    await removalRunner(new EngineApi({ call } as unknown as EngineTransport), queue)(planRemoval(finished), new Set(["trash"]));

    expect(queue.items[0]?.action).toBeUndefined();
  });
});

describe("notBroughtBack", () => {
  it("counts one file and several", () => {
    expect(notBroughtBack(1)).toBe("Bitwire couldn't bring back 1 file from the Trash.");
    expect(notBroughtBack(3)).toBe("Bitwire couldn't bring back 3 files from the Trash.");
  });
});
