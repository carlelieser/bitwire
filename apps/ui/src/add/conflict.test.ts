import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi } from "../engine/rpc.gen";
import { addFailure } from "./addFailure";
import { addInput, canOverwrite, checking, isOverwritten } from "./model";
import { addNotice, notAddedNotice } from "./notices";
import { submit } from "./submit";

const LINK = "https://files.example/a.zip";
const named = (name: string, isOverwriting?: boolean) => ({ ...checking(LINK), name, ...(isOverwriting === undefined ? {} : { isOverwriting }) });

describe("Overwrite on a row", () => {
  it("can be chosen only for a name the person typed, since a server's suggestion would change the file it replaces", () => {
    expect(canOverwrite(checking(LINK))).toBe(false);
    expect(canOverwrite(named("   "))).toBe(false);
    expect(canOverwrite(named(" report.pdf "))).toBe(true);
  });

  it("holds only while the row has a name", () => {
    expect(isOverwritten(named("report.pdf", true))).toBe(true);
    expect(isOverwritten(named("report.pdf", false))).toBe(false);
    expect(isOverwritten({ ...checking(LINK), isOverwriting: true })).toBe(false);
    expect(isOverwritten(named("", true))).toBe(false);
  });

  it("is sent as the row's own policy beside its name", () => {
    expect(addInput(named(" report.pdf ", true))).toEqual({ input: LINK, name: "report.pdf", options: { conflict: "overwrite" } });
  });

  it("sends nothing of the policy when it is off or the name is gone", () => {
    expect(addInput(named("report.pdf", false))).toEqual({ input: LINK, name: "report.pdf" });
    expect(addInput(named("  ", true))).toBe(LINK);
  });
});

describe("what an add says of the rows it left out", () => {
  it("lists the names of the rows skip left out, two and then a count", () => {
    const exists = (...names: string[]) => names.map((name) => ({ name, reason: "file_exists" }));

    expect(notAddedNotice([])).toBeUndefined();
    expect(notAddedNotice(exists("a.zip"))).toBe("Skipped a.zip: a file has this name.");
    expect(notAddedNotice(exists("a.zip", "b.zip", "c.zip", "d.zip"))).toBe("Skipped a.zip, b.zip and 2 more: a file has this name.");
  });

  it("joins it with the notice of options no job took, and says nothing when every row was added", () => {
    const row = (name: string) => named(name);

    expect(addNotice({ ids: [], jobs: [], notAdded: [], notApplied: [] })).toBeUndefined();
    expect(addNotice({ ids: [], jobs: [], notAdded: [{ entry: row("a.zip"), reason: "file_exists" }], notApplied: [row("b.zip")] })).toBe("Skipped a.zip: a file has this name. Options not applied to b.zip: already in downloads.");
  });

  it("words a reason it does not know neutrally, never as a clash", () => {
    const left = (name: string, reason: string) => ({ name, reason });

    expect(notAddedNotice([left("a.zip", "quota_reached")])).toBe("a.zip was not added.");
    expect(notAddedNotice([left("a.zip", "quota_reached"), left("b.zip", "quota_reached"), left("c.zip", "file_exists")])).toBe("a.zip, b.zip were not added. Skipped c.zip: a file has this name.");
  });

  it("is built from the engine's notAdded indices, which count the rows of the call", async () => {
    const result = { jobs: [], notAdded: [{ index: 1, reason: "file_exists" }, { index: 2, reason: "quota_reached" }] };
    const api = new EngineApi({ call: () => Promise.resolve(result) });
    const rows = [checking("https://files.example/first.zip"), named("report.pdf"), checking("https://files.example/third.zip")].map((entry, index) => ({ ...entry, input: `${LINK}?${index}` }));

    const added = await submit(api, { entries: rows, folder: "", isPaused: false });

    expect(added.notAdded.map(({ entry, reason }) => [entry.input, reason])).toEqual([[`${LINK}?1`, "file_exists"], [`${LINK}?2`, "quota_reached"]]);
  });
});

describe("the add dialog's alert for a refused policy", () => {
  it("says Overwrite needs a name, from the refused field and not from the message", () => {
    const refusal = new EngineError({ code: 1104, message: "anything the engine says", data: { kind: "invalid_input", field: "conflict", path: "inputs[0].options.conflict" } });

    expect(addFailure(refusal)).toBe("Overwrite needs the name of the file to replace. Type it in the row's Name field, or turn Overwrite off.");
  });
});
