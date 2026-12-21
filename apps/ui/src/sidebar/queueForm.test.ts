import { describe, expect, it } from "vitest";

import type { QueueView } from "../engine/rpc.gen";
import { canSave, createParams, draftOf, draftProblems, saveFailure, updateParams } from "./queueForm";

const folder = "/Users/me/Nightly";

function queue(overrides: Partial<QueueView> = {}): QueueView {
  return { id: "q1", name: "Nightly", maxActive: 2, isPaused: false, isDefault: false, ...overrides };
}

const others = [queue({ id: "d", name: "Default", isDefault: true })];

describe("draftOf", () => {
  it("starts a new queue blank, at three downloads, in the default folder", () => {
    expect(draftOf(undefined)).toEqual({ name: "", concurrency: "3", folder: "" });
  });

  it("starts from the queue being edited", () => {
    expect(draftOf(queue({ directory: folder }))).toEqual({ name: "Nightly", concurrency: "2", folder });
  });
});

describe("draftProblems", () => {
  const draft = { name: "Nightly", concurrency: "2", folder: "" };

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
    expect(createParams({ name: " Nightly ", concurrency: "4", folder: " " })).toEqual({ name: "Nightly", maxActive: 4 });
    expect(createParams({ name: "Nightly", concurrency: "4", folder })).toEqual({ name: "Nightly", maxActive: 4, directory: folder });
  });

  it("updates only what changed", () => {
    const edited = queue({ directory: folder });
    expect(updateParams(edited, draftOf(edited))).toEqual({ id: "q1" });
    expect(updateParams(edited, { name: "Night", concurrency: "2", folder })).toEqual({ id: "q1", name: "Night" });
    expect(updateParams(edited, { name: "Nightly", concurrency: "5", folder })).toEqual({ id: "q1", maxActive: 5 });
  });

  it("clears the folder with null and sets a new one as given", () => {
    expect(updateParams(queue({ directory: folder }), { name: "Nightly", concurrency: "2", folder: "" })).toEqual({ id: "q1", directory: null });
    expect(updateParams(queue(), { name: "Nightly", concurrency: "2", folder })).toEqual({ id: "q1", directory: folder });
  });
});

describe("saveFailure", () => {
  it("ends the engine's reason with the template's period, and adds no second one", () => {
    expect(saveFailure("a queue named Nightly already exists")).toBe("Bitwire couldn't save the queue: a queue named Nightly already exists.");
    expect(saveFailure("The engine connection closed: broken pipe.")).toBe("Bitwire couldn't save the queue: The engine connection closed: broken pipe.");
  });
});
