import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData } from "../engine/rpc.gen";
import { plain } from "../i18n";
import { folderRefusal as refusedWords, folderUnusable, folderWords as wordsOf, isFolderRefusal } from "./folderRefusal";

/** The words as plain text, which the cases below are about. */
const folderWords = (error: unknown) => (wordsOf(error) === undefined ? undefined : plain(wordsOf(error) ?? ""));
const folderRefusal = (error: unknown) => (refusedWords(error) === undefined ? undefined : plain(refusedWords(error) ?? ""));

const refusal = (data: ErrorData, message = "storage.default_dir is not an existing folder") => new EngineError({ code: 1104, message, data });
const ruled = (name: "notAbsolute" | "notFound" | "notADirectory" | "notWritable", message?: string) => refusal({ kind: "invalid_input", field: "storage.default_dir", path: "storage.default_dir", rule: { name } }, message);

describe("the words for a refused folder, from the rule alone", () => {
  it.each(["notFound", "notADirectory", "notWritable"] as const)("%s reads as choosing a folder that exists and can be saved to, whatever the message says", (name) => {
    expect(folderWords(ruled(name, "storage.default_dir is something else"))).toBe("Choose a folder that exists and that Bitwire can save to.");
    expect(folderUnusable()).toBe("Choose a folder that exists and that Bitwire can save to.");
  });

  it("notAbsolute reads as entering a full folder path", () => {
    expect(folderWords(ruled("notAbsolute", "storage.default_dir is not an absolute path"))).toBe("Enter a full folder path.");
  });

  it("any other rule reads with the engine's reason, key and closing period taken out", () => {
    const backup = refusal({ kind: "invalid_input", field: "directory", rule: { name: "backupDisk" } as never }, "storage.default_dir is a backup disk.");
    expect(folderWords(backup)).toBe("Bitwire couldn't use that folder: is a backup disk.");
  });

  it("a refusal of the download folder with no rule is worded with the reason, without the key", () => {
    expect(folderWords(refusal({ kind: "invalid_input", field: "storage.default_dir" }, "storage.default_dir is odd"))).toBe("Bitwire couldn't use that folder: is odd.");
  });

  it("is nothing for a refusal that is no folder's, or one that is not the engine's", () => {
    expect(folderWords(refusal({ kind: "invalid_input", path: "connections.per_job" }))).toBeUndefined();
    expect(folderWords(refusal({ kind: "invalid_input", allowed: { name: "oneOf", values: ["a"] } }))).toBeUndefined();
    expect(folderWords(refusal({ kind: "invalid_input", field: "storage.default_dir", locked: { layer: "policy" } as never }))).toBeUndefined();
    expect(folderWords(new Error("Bitwire isn't connected to the engine."))).toBeUndefined();
  });
});

describe("the words for a refused change that held the download folder", () => {
  it("is the rule's, as for any folder", () => {
    expect(folderRefusal(ruled("notFound"))).toBe(folderUnusable());
  });

  it("gives the engine's reason, in words about the folder, for a refusal that is no rule's", () => {
    expect(folderRefusal(refusal({ kind: "storage" }, "the disk is gone"))).toBe("Bitwire couldn't use that folder: the disk is gone.");
    expect(folderRefusal(refusal({ kind: "storage" }, "the disk is gone."))).toBe("Bitwire couldn't use that folder: the disk is gone.");
  });

  it("leaves a locked setting and what is not the engine's to others", () => {
    expect(folderRefusal(refusal({ kind: "forbidden", locked: { layer: "policy" } as never }))).toBeUndefined();
    expect(folderRefusal(new Error("Bitwire isn't connected to the engine."))).toBeUndefined();
  });
});

describe("which refusals are a folder's", () => {
  it("are those with a folder rule or the download folder as the field, and nothing else", () => {
    expect(isFolderRefusal(ruled("notFound"))).toBe(true);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", field: "directory", rule: { name: "notAbsolute" } }))).toBe(true);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", field: "storage.default_dir" }))).toBe(true);
    expect(isFolderRefusal(refusal({ kind: "invalid_input" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", path: "connections.per_job" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "storage" }))).toBe(false);
    expect(isFolderRefusal(new Error("Bitwire isn't connected to the engine."))).toBe(false);
  });

  it("is not the folder's when the engine says a setting is fixed", () => {
    const locked = { key: "storage.default_dir", layer: "policy" } as never;
    expect(isFolderRefusal(refusal({ kind: "invalid_input", field: "storage.default_dir", locked }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "forbidden", locked }))).toBe(false);
  });
});
