import { describe, expect, it } from "vitest";

import { checkDataFolder, FULL_UNKNOWN_WORD, FULL_WORD } from "./fakeFull";

describe("checkDataFolder", () => {
  it("refuses as the engine does when the data folder's disk is full", () => {
    expect(() => checkDataFolder([`https://example.com/${FULL_WORD}.iso`])).toThrow(
      expect.objectContaining({ data: { kind: "storage", storage: "no_space", volume: "Macintosh HD" } }),
    );
  });

  it("names no volume when asked for an unknown one", () => {
    expect(() => checkDataFolder([FULL_UNKNOWN_WORD])).toThrow(
      expect.objectContaining({ message: "the disk where Bitwire keeps its data is full", data: { kind: "storage", storage: "no_space" } }),
    );
  });

  it("lets any other change through", () => {
    expect(() => checkDataFolder(["https://example.com/a.iso", 4, null])).not.toThrow();
  });
});
