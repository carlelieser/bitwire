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
});
