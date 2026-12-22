import { describe, expect, it } from "vitest";

import { tagKeyAction, wordsIn } from "./tags";

describe("tag list typing", () => {
  it("splits typed text at spaces and commas, dropping the empty", () => {
    expect(wordsIn(" iso, zip  7z,,")).toEqual(["iso", "zip", "7z"]);
    expect(wordsIn("  ")).toEqual([]);
  });

  it("adds on Enter and on a comma", () => {
    expect(tagKeyAction("Enter", "iso", 2)).toBe("add");
    expect(tagKeyAction(",", "iso", 2)).toBe("add");
  });

  it("leaves Enter in an empty field to what holds the field, and a comma there is still taken", () => {
    expect(tagKeyAction("Enter", "", 2)).toBe("none");
    expect(tagKeyAction("Enter", "  ", 2)).toBe("none");
    expect(tagKeyAction(",", "", 2)).toBe("add");
  });

  it("takes the last tag back on Backspace only in an empty field with tags", () => {
    expect(tagKeyAction("Backspace", "", 2)).toBe("removeLast");
    expect(tagKeyAction("Backspace", "i", 2)).toBe("none");
    expect(tagKeyAction("Backspace", "", 0)).toBe("none");
  });

  it("leaves other keys alone", () => {
    expect(tagKeyAction("a", "", 2)).toBe("none");
  });
});
