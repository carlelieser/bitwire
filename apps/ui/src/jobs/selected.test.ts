import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { createRefresh } from "./hooks";
import { createSelected } from "./selected";
import { EMPTY, type Selection } from "./selection";
import { JobTable } from "./table";

const kept = (...ids: string[]): Selection => ({ selected: new Set(ids), anchor: null, focus: null });

describe("createSelected", () => {
  it("reads no job from ids a window kept while the table has none of them", () => {
    createRoot((dispose) => {
      const refresh = createRefresh();
      const selected = createSelected(new JobTable(), refresh, createSignal<Selection>(kept("a", "b")));

      expect(selected.selected()).toEqual([]);
      dispose();
    });
  });

  it("reads the kept ids that the table has", () => {
    createRoot((dispose) => {
      const table = new JobTable();
      table.load([{ id: "a", state: "paused", queue: "q" } as JobView]);
      const selected = createSelected(table, createRefresh(), createSignal<Selection>(kept("a", "b")));

      expect(selected.selected().map((row) => row.job.id)).toEqual(["a"]);
      expect(createSelected(table, createRefresh(), createSignal(EMPTY)).selected()).toEqual([]);
      dispose();
    });
  });
});
