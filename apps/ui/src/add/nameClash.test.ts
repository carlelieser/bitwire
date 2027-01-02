import { describe, expect, it } from "vitest";

import type { RowPreview } from "../engine/rpc.gen";
import { plain } from "../i18n";
import { checking, type Entry } from "./model";
import { clashLine, isReplaceRuledOut, MAX_PREVIEW_ROWS, previewInput, previewQuestion } from "./nameClash";

const LINK = "https://files.example/a.zip";
const ready = (suggestedName?: string): Entry => ({ ...checking(LINK), status: { kind: "ready", probe: { hasRanges: true, ...(suggestedName === undefined ? {} : { suggestedName }) } } });

describe("the row the engine is asked about", () => {
  it("carries the typed name, else the probe's, and never both", () => {
    expect(previewInput({ ...ready("server.zip"), name: " mine.zip " })).toEqual({ input: LINK, name: "mine.zip" });
    expect(previewInput({ ...ready("server.zip"), name: "  " })).toEqual({ input: LINK, suggestedName: "server.zip" });
    expect(previewInput(checking(LINK))).toEqual({ input: LINK });
  });

  it("carries Overwrite as the row's own policy while it is on, as the add sends it", () => {
    const typed = { ...ready("server.zip"), name: "mine.zip" };

    expect(previewInput({ ...typed, isOverwriting: true })).toEqual({ input: LINK, name: "mine.zip", conflict: "overwrite" });
    expect(previewInput({ ...typed, isOverwriting: false })).toEqual({ input: LINK, name: "mine.zip" });
    expect(previewInput({ ...ready("server.zip"), isOverwriting: true })).toEqual({ input: LINK, suggestedName: "server.zip" });
  });

  it("carries the type the probe found, so sorting places the row as its job will be", () => {
    const typed: Entry = { ...checking(LINK), name: "minutes", status: { kind: "ready", probe: { hasRanges: true, mime: "application/pdf" } } };

    expect(previewInput(typed)).toEqual({ input: LINK, name: "minutes", mime: "application/pdf" });
  });

  it("carries the category the person chose, and none the rules picked", () => {
    expect(previewInput({ ...checking(LINK), category: "video" })).toEqual({ input: LINK, category: "video" });
  });
});

describe("the question about the checked rows", () => {
  const rows = [{ ...ready("a.zip"), isChecked: false }, { ...ready("b.zip"), input: `${LINK}?b` }];

  it("asks about the rows the add would make, with the folder and queue they share", () => {
    const question = previewQuestion({ entries: rows, folder: " /data ", queue: "q1" }, true);

    expect(question).toEqual([{ inputs: [{ input: `${LINK}?b`, suggestedName: "b.zip" }], options: { directory: "/data", queue: "q1" } }]);
  });

  it("splits more than one question's worth of rows into pages, in order", () => {
    const many = Array.from({ length: MAX_PREVIEW_ROWS + 2 }, (_, index) => ({ ...ready(`${index}.zip`), input: `${LINK}?${index}` }));

    const question = previewQuestion({ entries: many, folder: "" }, true);

    expect(question).toHaveLength(2);
    expect(question?.[0]?.inputs).toHaveLength(MAX_PREVIEW_ROWS);
    expect(question?.[0]?.inputs.at(-1)?.input).toBe(`${LINK}?${MAX_PREVIEW_ROWS - 1}`);
    expect(question?.[1]?.inputs.map((input) => input.input)).toEqual([`${LINK}?${MAX_PREVIEW_ROWS}`, `${LINK}?${MAX_PREVIEW_ROWS + 1}`]);
  });

  it("asks nothing while no row is to be added or the folder is not a full path", () => {
    expect(previewQuestion({ entries: [{ ...ready(), isChecked: false }], folder: "" }, true)).toBeUndefined();
    expect(previewQuestion({ entries: rows, folder: "data" }, false)).toBeUndefined();
  });
});

describe("the words for what the engine said of a name", () => {
  const line = (preview: RowPreview) => {
    const found = clashLine(preview);
    return found === undefined ? undefined : { text: plain(found.text), severity: found.severity };
  };

  it("names the new name only when numbering changed it", () => {
    expect(line({ kind: "save_as", name: "a (1).zip", numbered: true })).toEqual({ text: "Will save as a (1).zip", severity: "info" });
    expect(line({ kind: "save_as", name: "a.zip", numbered: false })).toBeUndefined();
  });

  it("says a file is replaced, and what a policy that stops does", () => {
    expect(line({ kind: "replace", name: "a.zip" })).toEqual({ text: "Will replace a.zip; the old file goes to the Trash", severity: "info" });
    expect(line({ kind: "left_out" })).toEqual({ text: "Won't be added: a file has this name", severity: "warning" });
    expect(line({ kind: "will_fail", policy: "fail" })?.severity).toBe("warning");
    expect(line({ kind: "folder_in_the_way" })).toEqual({ text: "Can't replace: a folder has this name", severity: "warning" });
  });

  it("says nothing of a row with no name to try, or a name the add refuses, nor before an answer", () => {
    expect(line({ kind: "unnamed" })).toBeUndefined();
    expect(line({ kind: "invalid_name" })).toBeUndefined();
    expect(clashLine(undefined)).toBeUndefined();
  });
});

describe("whether a line rules out replacing the row's own name", () => {
  it("does when the name is numbered or a folder has it, and not when it is replaced, kept, or not yet known", () => {
    expect(isReplaceRuledOut({ kind: "save_as", name: "a (1).pdf", numbered: true })).toBe(true);
    expect(isReplaceRuledOut({ kind: "folder_in_the_way" })).toBe(true);
    expect(isReplaceRuledOut({ kind: "replace", name: "a.pdf" })).toBe(false);
    expect(isReplaceRuledOut({ kind: "save_as", name: "a.pdf", numbered: false })).toBe(false);
    expect(isReplaceRuledOut(undefined)).toBe(false);
  });
});
