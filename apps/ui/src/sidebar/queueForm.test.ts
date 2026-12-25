import { describe, expect, it } from "vitest";

import type { ErrorField, LimitRule, QueueView } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { plain } from "../i18n";
import { canSave, createParams, draftOf, draftProblems, saveFailure, saveRefusal, updateParams } from "./queueForm";

const folder = "/Users/me/Nightly";

function queue(overrides: Partial<QueueView> = {}): QueueView {
  return { id: "q1", name: "Nightly", maxActive: 2, isPaused: false, isDefault: false, ...overrides };
}

const NO_LIMIT = { isOn: false, amount: "", unit: "MB" } as const;
const blank = { name: "Nightly", concurrency: "2", folder: "", limit: NO_LIMIT };

const others = [queue({ id: "d", name: "Default", isDefault: true })];

describe("draftOf", () => {
  it("starts a new queue blank, at three downloads, in the default folder", () => {
    expect(draftOf(undefined)).toEqual({ name: "", concurrency: "3", folder: "", limit: NO_LIMIT });
  });

  it("starts from the queue being edited", () => {
    expect(draftOf(queue({ directory: folder }))).toEqual({ name: "Nightly", concurrency: "2", folder, limit: NO_LIMIT });
  });
});

describe("draftProblems", () => {
  const draft = { name: "Nightly", concurrency: "2", folder: "", limit: NO_LIMIT };

  it("accepts a named queue running 1 to 32 downloads in the default or a full folder", () => {
    expect(canSave(draftProblems(draft, others))).toBe(true);
    expect(canSave(draftProblems({ ...draft, concurrency: "32", folder }, others))).toBe(true);
  });

  it("needs a name of at most 64 characters that no other queue has", () => {
    expect(draftProblems({ ...draft, name: "  " }, others).name).toBe("Enter a name.");
    expect(draftProblems({ ...draft, name: "x".repeat(65) }, others).name).toBe("Use at most 64 characters.");
    expect(plain(draftProblems({ ...draft, name: " default " }, others).name ?? "")).toBe("A queue named Default already exists.");
    expect(canSave(draftProblems({ ...draft, name: "x".repeat(64) }, others))).toBe(true);
  });

  it("needs a whole number of downloads from 1 to 32", () => {
    for (const concurrency of ["0", "33", "2.5", "", "two"]) {
      expect(draftProblems({ ...draft, concurrency }, others).concurrency).toBe("Enter a whole number from 1 to 32.");
    }
  });

  it("needs a full folder path when a folder is given", () => {
    expect(draftProblems({ ...draft, folder: "Downloads/x" }, others).folder).toBe("Enter a full folder path.");
    expect(canSave(draftProblems({ ...draft, folder: "Downloads/x" }, others))).toBe(false);
  });
});

describe("params", () => {
  it("creates with the trimmed values, leaving a blank folder out", () => {
    expect(createParams({ ...blank, name: " Nightly ", concurrency: "4", folder: " " })).toEqual({ name: "Nightly", maxActive: 4 });
    expect(createParams({ ...blank, name: "Nightly", concurrency: "4", folder })).toEqual({ name: "Nightly", maxActive: 4, directory: folder });
  });

  it("updates only what changed", () => {
    const edited = queue({ directory: folder });
    expect(updateParams(edited, draftOf(edited))).toEqual({ id: "q1" });
    expect(updateParams(edited, { ...blank, name: "Night", folder })).toEqual({ id: "q1", name: "Night" });
    expect(updateParams(edited, { ...blank, concurrency: "5", folder })).toEqual({ id: "q1", maxActive: 5 });
  });

  it("clears the folder with null and sets a new one as given", () => {
    expect(updateParams(queue({ directory: folder }), { ...blank, folder: "" })).toEqual({ id: "q1", directory: null });
    expect(updateParams(queue(), { ...blank, folder })).toEqual({ id: "q1", directory: folder });
  });
});

describe("saveFailure", () => {
  it("ends the engine's reason with the template's period, and adds no second one", () => {
    expect(saveFailure("a queue named Nightly already exists")).toBe("Bitwire couldn't save the queue: a queue named Nightly already exists.");
    expect(saveFailure("The engine connection closed: broken pipe.")).toBe("Bitwire couldn't save the queue: The engine connection closed: broken pipe.");
  });
});

describe("speed limit", () => {
  const limited = (downloadLimit: number) => queue({ downloadLimit });
  const refusal = (field: ErrorField, rule: LimitRule) => new EngineError({ code: 1104, message: "the engine's own words", data: { kind: "invalid_input", field, rule } });

  it("shows the queue's stored limit, and none for a queue without one", () => {
    expect(draftOf(limited(5_000_000)).limit).toEqual({ isOn: true, amount: "5", unit: "MB" });
    expect(draftOf(limited(1_500_000)).limit).toEqual({ isOn: true, amount: "1.5", unit: "MB" });
    expect(draftOf(limited(500_000)).limit).toEqual({ isOn: true, amount: "500", unit: "KB" });
    expect(draftOf(queue()).limit.isOn).toBe(false);
  });

  it("sends bytes per second, and nothing for no limit", () => {
    expect(createParams({ ...blank, limit: { isOn: true, amount: "5", unit: "MB" } })).toEqual({ name: "Nightly", maxActive: 2, downloadLimit: 5_000_000 });
    expect(createParams({ ...blank, limit: { isOn: true, amount: "500", unit: "KB" } }).downloadLimit).toBe(500_000);
    expect(createParams({ ...blank, limit: { isOn: false, amount: "5", unit: "MB" } })).not.toHaveProperty("downloadLimit");
  });

  it("updates the limit only when it changed, and clears it with null", () => {
    const current = limited(5_000_000);
    expect(updateParams(current, draftOf(current))).toEqual({ id: "q1" });
    expect(updateParams(current, { ...blank, limit: { isOn: true, amount: "10", unit: "MB" } })).toEqual({ id: "q1", downloadLimit: 10_000_000 });
    expect(updateParams(current, { ...blank, limit: { isOn: false, amount: "5", unit: "MB" } })).toEqual({ id: "q1", downloadLimit: null });
    expect(updateParams(queue(), draftOf(queue()))).toEqual({ id: "q1" });
    expect(updateParams(queue(), { ...blank, limit: { isOn: true, amount: "1", unit: "KB" } })).toEqual({ id: "q1", downloadLimit: 1_000 });
  });

  it("holds the sheet back while a limit is out of range or not a number", () => {
    const withLimit = (amount: string, unit: "KB" | "MB" = "MB") => draftProblems({ ...blank, limit: { isOn: true, amount, unit } }, others);

    expect(withLimit("5").limit).toBeUndefined();
    for (const [amount, unit, problem] of [["", "MB", "such as 5 or 500k."], ["abc", "MB", "such as 5 or 500k."], ["0.5", "KB", "from 1 KB/s to 100 GB/s."], ["100001", "MB", "from 1 KB/s to 100 GB/s."]] as const) {
      expect(withLimit(amount, unit).limit).toBe(`Enter a speed ${problem}`);
      expect(canSave(withLimit(amount, unit))).toBe(false);
    }
    expect(canSave(draftProblems({ ...blank, limit: { isOn: false, amount: "abc", unit: "MB" } }, others))).toBe(true);
  });

  it("words a refused queue limit from its field and rule, under the limit field", () => {
    const outOfRange = { name: "outOfRange", min: 1_000, max: 100_000_000_000 } as const;
    expect(saveRefusal(refusal("downloadLimit", outOfRange))).toEqual({ field: "limit", text: "Enter a speed from 1 KB/s to 100 GB/s." });
    expect(saveRefusal(refusal("downloadLimit", { name: "notARate" }))).toEqual({ field: "limit", text: "Enter a speed such as 5 or 500k." });
  });

  it("words a setting the policy fixes from its layer, on the sheet", () => {
    const locked = new EngineError({ code: 1104, message: "engine text", data: { kind: "invalid_input", locked: { key: "limits.download", layer: "policy" } } });

    expect(saveRefusal(locked)).toEqual({ field: "sheet", text: "Set by your organization's policy." });
  });

  it("routes by the refusal's field, not by which control changed", () => {
    expect(saveRefusal(refusal("limits.download", { name: "notARate" })).field).toBe("sheet");
  });

  it("falls back to the engine's message for a refusal it has no wording for", () => {
    const unknown = new EngineError({ code: 1104, message: "name is taken", data: { kind: "invalid_input" } });
    expect(saveRefusal(unknown)).toEqual({ field: "sheet", text: "name is taken" });
    expect(saveRefusal(new Error("closed"))).toEqual({ field: "sheet", text: "closed" });
  });
});
