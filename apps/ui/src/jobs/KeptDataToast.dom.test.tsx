import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { ToastHost } from "../components/ToastHost";
import { ToastQueue } from "../components/toasts";
import { EngineApi, type JobState, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { person } from "../testing/user";
import { planRemoval } from "./removal";
import { removalRunner } from "./runners";
import type { Row } from "./table";

/** An engine whose removals keep the data of the second job, and that records each call. */
function keepingEngine(trashed: number) {
  const calls: string[] = [];
  const transport = {
    call: (method: string, params: { ids?: string[] }) => {
      calls.push(method);
      if (method === "job.restore") {
        return Promise.resolve({ jobs: [], restoredCount: 2, filesNotRestored: [], filesNotRestoredCount: 0, remainingCount: 0 });
      }
      const ids = params.ids ?? [];
      const kept = [{ id: "j1", storage: "permission_denied" }];
      return Promise.resolve({ removed: ids, removedCount: ids.length, trashedCount: trashed, skippedCount: 0, dataKept: kept, dataKeptCount: 1, undo: "u1" });
    },
  } as unknown as EngineTransport;
  return { api: new EngineApi(transport), calls };
}

const rows = (...states: JobState[]): Row[] => states.map((state, index) => ({ job: { id: `j${index}`, state } as JobView, speed: 0, connections: 0, revision: 0 }));

describe("a removal whose data stayed", () => {
  it("tells after a Cancel that the partial data stayed, and Undo brings the jobs back", async () => {
    const { api, calls } = keepingEngine(0);
    const queue = new ToastQueue();
    render(() => <ToastHost queue={queue} />);
    await removalRunner(api, queue)(planRemoval(rows("active", "paused")), new Set(["data"]));

    expect(await screen.findByText("Canceled 2 downloads. The partial data of 1 download stayed in its folder.")).toBeTruthy();
    await person().click(screen.getByRole("button", { name: "Undo" }));

    expect(calls).toEqual(["job.remove", "job.restore"]);
  });

  it("tells after a Remove to the Trash which file stayed in its folder", async () => {
    const { api } = keepingEngine(1);
    const queue = new ToastQueue();
    render(() => <ToastHost queue={queue} />);
    await removalRunner(api, queue)(planRemoval(rows("complete", "complete")), new Set(["trash"]));

    expect(await screen.findByText("Removed 2 downloads. Moved 1 file to the Trash. 1 file stayed in its folder.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
  });
});
