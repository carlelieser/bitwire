import { createComputed, createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { job } from "../sidebar/fixtures";
import { createRowSignals } from "./rowSignals";
import { JobTable } from "./table";

function progress(id: string, completedBytes: number) {
  return { method: "job.progress", params: { seq: 1, jobs: [{ id, completedBytes, totalBytes: 100, bytesPerSecond: 5, connections: 4 }] } };
}

/** A table of two jobs, a revision to bump, and what each job's row told its readers. */
function watched() {
  const table = new JobTable();
  table.load([job("j1", { state: "active", totalBytes: 100 }), job("j2", { state: "active", totalBytes: 100 })]);
  const [revision, setRevision] = createSignal(0);
  const seen: Record<string, number[]> = { j1: [], j2: [] };
  for (const id of ["j1", "j2"]) {
    const { row } = createRowSignals({ row: (each) => table.row(each), isOutside: () => false }, revision, () => id);
    createComputed(() => seen[id]?.push(row()?.job.completedBytes ?? -1));
  }
  const refresh = () => setRevision((value) => value + 1);
  return { table, refresh, seen };
}

describe("a slot's row", () => {
  it("is read again only when its own job progressed", () => {
    createRoot((dispose) => {
      const { table, refresh, seen } = watched();

      table.apply(progress("j1", 40));
      refresh();
      refresh();

      expect(seen["j1"]).toEqual([0, 40]);
      expect(seen["j2"]).toEqual([0]);
      dispose();
    });
  });

  it("tells its readers when the job is gone", () => {
    createRoot((dispose) => {
      const { table, refresh, seen } = watched();

      table.apply({ method: "job.removed", params: { seq: 2, id: "j2" } });
      refresh();

      expect(seen["j2"]).toEqual([0, -1]);
      dispose();
    });
  });
});
