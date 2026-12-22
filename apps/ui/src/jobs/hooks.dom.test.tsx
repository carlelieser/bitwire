import { createEffect, createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { createEdit } from "./hooks";
import { JobTable } from "./table";

describe("createEdit while open", () => {
  it("is read again at each revision of the table, and keeps a job the table lost as it was last seen", () => {
    const table = new JobTable();
    table.load([{ id: "j1", name: "a.iso", state: "paused", category: "disk_images" } as JobView]);
    const seen: (string | undefined)[] = [];
    const [revision, setRevision] = createSignal(0);
    const edit = createRoot(() => {
      const opened = createEdit(table, revision);
      opened.ask(["j1"]);
      createEffect(() => seen.push(opened.jobs()?.[0]?.category));
      return opened;
    });

    table.load([{ id: "j1", name: "a.iso", state: "paused", category: "documents" } as JobView]);
    setRevision(1);
    table.load([]);
    setRevision(2);
    edit.close();

    expect(seen).toEqual(["disk_images", "documents", "documents", undefined]);
  });
});
