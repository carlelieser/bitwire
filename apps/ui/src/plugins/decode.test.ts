// Hostile documents are refused or held to their bounds before anything is
// drawn (PLUGINS §7.5).

import { describe, expect, it } from "vitest";

import { checkDescription, checkForm } from "./decode";
import { TEXT_BOUNDS } from "./text";

const field = (id: string, label = "Label") => ({ id, type: "bool", label });

describe("checkDescription", () => {
  it("refuses 10,000 fields before reading one", () => {
    const settings = Array.from({ length: 10_000 }, (_, index) => field(`f${index}`));
    expect(checkDescription({ version: 1, settings })).toEqual({ isValid: false, problem: "The document is larger than 64 KiB." });
  });

  it("refuses a megabyte string", () => {
    expect(checkDescription({ version: 1, settings: [field("a", "x".repeat(1024 * 1024))] }).isValid).toBe(false);
  });

  it("refuses lists nested a thousand deep without walking them recursively", () => {
    let nested: unknown = [];
    for (let level = 0; level < 1_000; level++) {
      nested = [nested];
    }
    expect(checkDescription({ version: 1, groups: nested })).toEqual({ isValid: false, problem: "The document nests too deep." });
  });

  it("keeps markup in a label as the text it is", () => {
    const checked = checkDescription({ version: 1, settings: [field("a", "<img src=x onerror=alert(1)><b>Bold</b>")] });
    expect(checked.isValid && checked.value.settings[0]?.label).toBe("<img src=x onerror=alert(1)><b>Bold</b>");
  });

  it("cuts a long label to its bound and ends it with an ellipsis", () => {
    const checked = checkDescription({ version: 1, settings: [field("a", "y".repeat(10_000))] });
    const label = checked.isValid ? (checked.value.settings[0]?.label ?? "") : "";
    expect([...label]).toHaveLength(TEXT_BOUNDS.label);
    expect(label.endsWith("…")).toBe(true);
  });

  it("keeps an info field's text to the long bound and other descriptions to the prose bound", () => {
    const long = "z".repeat(5_000);
    const checked = checkDescription({ version: 1, settings: [{ id: "i", type: "info", label: "I", description: long }, { id: "s", type: "string", label: "S", description: long }] });
    const [info, other] = checked.isValid ? checked.value.settings : [];
    expect([...(info?.description ?? "")]).toHaveLength(TEXT_BOUNDS.long);
    expect([...(other?.description ?? "")]).toHaveLength(TEXT_BOUNDS.prose);
  });

  it("says where a value is wrong without quoting it", () => {
    expect(checkDescription({ version: 1, columns: [{ id: "c", label: "secret-value", metaKey: 5 }] })).toEqual({ isValid: false, problem: "`document.columns[0].metaKey` is not valid" });
  });
});

describe("checkForm", () => {
  it("reads a form document", () => {
    const form = checkForm({ title: "Answer", message: "Pick one.", fields: [field("a")], submit: "Send" });
    expect(form.isValid && form.value).toMatchObject({ title: "Answer", message: "Pick one.", submit: "Send" });
  });

  it("refuses one without a submit label", () => {
    expect(checkForm({ title: "Answer", fields: [] }).isValid).toBe(false);
  });
});
