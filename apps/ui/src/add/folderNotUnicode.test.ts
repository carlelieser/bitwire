import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorField } from "../engine/rpc.gen";
import { folderNotUnicodeText } from "./folderNotUnicode";
import { AddFailure } from "./submit";

function refusal(field: ErrorField): EngineError {
  return new EngineError({ code: 1104, message: "the folder's name is not valid Unicode", data: { kind: "invalid_input", detail: "folder_not_unicode", field } });
}

describe("a folder whose name is not valid text", () => {
  it("is worded for the folder given, never with the engine's message", () => {
    expect(folderNotUnicodeText(refusal("directory"))).toBe("This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.");
  });

  it("is worded for the system's download folder when the add gave none, however the add failed", () => {
    expect(folderNotUnicodeText(new AddFailure(refusal("storage.default_dir"), []))).toBe("Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General.");
  });

  it("is no such refusal for another one about the folder", () => {
    const claimed = new EngineError({ code: 1104, message: "inside", data: { kind: "invalid_input", field: "directory", jobId: "01BX5ZZKBKACTAV9WEVGEMMVR1" } });

    expect(folderNotUnicodeText(claimed)).toBeUndefined();
  });
});
