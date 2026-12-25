import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData } from "../engine/rpc.gen";
import { folderRefusal, folderUnusable, isFolderRefusal } from "./folderRefusal";

const refusal = (data: ErrorData, message = "storage.default_dir is not an existing folder") => new EngineError({ code: 1104, message, data });

describe("the words for a refused download folder", () => {
  it("never carry the setting's key: a plain refusal of the value is the folder's", () => {
    expect(folderRefusal(refusal({ kind: "invalid_input" }))).toBe(folderUnusable());
    expect(folderUnusable()).toBe("Choose a folder that exists and that Bitwire can save to.");
  });

  it("give the engine's reason, in words about the folder, for any other refusal", () => {
    expect(folderRefusal(refusal({ kind: "storage" }, "the disk is gone"))).toBe("Bitwire couldn't use that folder: \u2068the disk is gone\u2069.");
  });

  it("end with one period, not two, when the reason has its own", () => {
    expect(folderRefusal(refusal({ kind: "storage" }, "the disk is gone."))).toBe("Bitwire couldn't use that folder: \u2068the disk is gone\u2069.");
  });

  it("leave a refusal the window words elsewhere, and one that is not the engine's", () => {
    expect(folderRefusal(refusal({ kind: "invalid_input", field: "directory" }))).toBeUndefined();
    expect(folderRefusal(refusal({ kind: "invalid_input", allowed: { name: "oneOf", values: ["a"] } }))).toBeUndefined();
    expect(folderRefusal(refusal({ kind: "forbidden", locked: { layer: "policy" } as never }))).toBeUndefined();
    expect(folderRefusal(new Error("Bitwire isn't connected to the engine."))).toBeUndefined();
  });
});

describe("which refusals are the folder's in the welcome flow", () => {
  it("are a plain invalid_input, or one that names the folder, and nothing else", () => {
    expect(isFolderRefusal(refusal({ kind: "invalid_input" }))).toBe(true);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", path: "storage.default_dir" }))).toBe(true);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", path: "connections.per_job" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "invalid_input", field: "directory" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "storage" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "internal" }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "invalid_params" }))).toBe(false);
    expect(isFolderRefusal(new Error("Bitwire isn't connected to the engine."))).toBe(false);
  });

  it("is not the folder's when the engine says a setting is fixed, in the shape it sends: invalid_input with data.locked", () => {
    const locked = { key: "storage.default_dir", layer: "policy" } as never;
    expect(isFolderRefusal(refusal({ kind: "invalid_input", locked }))).toBe(false);
    expect(isFolderRefusal(refusal({ kind: "forbidden", locked }))).toBe(false);
  });
});
