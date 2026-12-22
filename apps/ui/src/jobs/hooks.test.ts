import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import type { JobAction } from "./actions";
import { createEdit, whileConnected } from "./hooks";
import { JobTable } from "./table";

describe("whileConnected", () => {
  const run = (isDimmed: boolean, action: JobAction) => {
    const seen: string[] = [];
    whileConnected(() => isDimmed, (done, ids) => seen.push(`${done} ${ids.join()}`))(action, ["a"]);
    return seen;
  };

  it("runs every action while the engine is connected", () => {
    expect(run(false, "pause")).toEqual(["pause a"]);
  });

  it("drops engine actions while the list is dimmed", () => {
    expect(run(true, "pause")).toEqual([]);
    expect(run(true, "remove")).toEqual([]);
    expect(run(true, "restart")).toEqual([]);
  });

  it("still opens and reveals files while dimmed", () => {
    expect(run(true, "open")).toEqual(["open a"]);
    expect(run(true, "reveal")).toEqual(["reveal a"]);
  });
});

describe("createEdit", () => {
  const table = new JobTable();
  table.load([{ id: "j1", name: "a.iso", state: "paused" } as JobView]);

  it("opens on Name for Edit and on Checksum for Add checksum", () => {
    const edit = createEdit(table, () => 0);
    edit.askChecksum(["j1"]);
    expect([edit.focus(), edit.jobs()?.map((job) => job.id)]).toEqual(["checksum", ["j1"]]);

    edit.close();
    edit.ask(["j1"]);
    expect(edit.focus()).toBe("name");
  });

  it("hands over the jobs as the table has them once it is updated, and the last seen of one it lost", () => {
    createRoot((dispose) => {
      const live = new JobTable();
      live.load([{ id: "j1", name: "a.iso", state: "paused" } as JobView, { id: "j2", name: "b.iso", state: "paused" } as JobView]);
      const [revision, setRevision] = createSignal(0);
      const edit = createEdit(live, revision);
      edit.ask(["j1", "j2"]);
      expect(edit.jobs()?.map((job) => job.name)).toEqual(["a.iso", "b.iso"]);

      live.load([{ id: "j1", name: "renamed.iso", state: "paused" } as JobView]);
      setRevision(1);

      expect(edit.jobs()?.map((job) => job.name)).toEqual(["renamed.iso", "b.iso"]);
      expect(edit.gone()).toEqual(["j2"]);
      edit.close();
      expect(edit.jobs()).toBeNull();
      dispose();
    });
  });
});
