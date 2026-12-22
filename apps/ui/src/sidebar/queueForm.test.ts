import { describe, expect, it } from "vitest";

import type { QueueView } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { canSave, createParams, draftOf, draftProblems, isLimitRefusal, saveFailure, updateParams } from "./queueForm";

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
    expect(draftProblems({ ...draft, name: " default " }, others).name).toBe("A queue named default already exists.");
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
  const refusal = (kind: "invalid_input" | "not_found") => new EngineError({ code: 1104, message: "a speed limit is outside 1KB to 100GB per second", data: { kind } });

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
    for (const [amount, unit] of [["", "MB"], ["abc", "MB"], ["0.5", "KB"], ["100001", "MB"]] as const) {
      expect(withLimit(amount, unit).limit).toBe("Enter a speed from 1 KB/s to 100 GB/s.");
      expect(canSave(withLimit(amount, unit))).toBe(false);
    }
    expect(canSave(draftProblems({ ...blank, limit: { isOn: false, amount: "abc", unit: "MB" } }, others))).toBe(true);
  });

  it("puts the engine's refusal under the limit when the limit alone was sent", () => {
    const current = limited(5_000_000);
    const changed = { ...blank, limit: { isOn: true, amount: "10", unit: "MB" } as const };

    expect(isLimitRefusal(refusal("invalid_input"), current, changed)).toBe(true);
    expect(isLimitRefusal(refusal("invalid_input"), current, { ...changed, name: "Night" })).toBe(false);
    expect(isLimitRefusal(refusal("invalid_input"), undefined, changed)).toBe(false);
    expect(isLimitRefusal(refusal("not_found"), current, changed)).toBe(false);
    expect(isLimitRefusal(new Error("closed"), current, changed)).toBe(false);
  });
});
