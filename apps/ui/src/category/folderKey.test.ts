// The pairs are the engine's (crates/bw-core/tests/it/name_folding.rs).

import { describe, expect, it } from "vitest";

import { folderKey } from "./folderKey";

describe("the folder key of a category's name", () => {
  it.each([
    ["\u03c2", "\u03c3"],
    ["\u017f", "s"],
    ["\u00b5", "\u03bc"],
    ["\u03d0", "\u03b2"],
    ["\u1e9b", "\u1e61"],
    ["Stra\u00dfe", "STRASSE"],
    ["\u1e9e", "ss"],
    ["\u212a", "k"],
    ["\u0131", "i"],
    ["\ufb03", "ffi"],
    ["Cafe\u0301", "caf\u00e9"],
  ])("joins %j and %j", (one, other) => {
    expect(folderKey(one)).toBe(folderKey(other));
  });

  it("keeps names that differ apart", () => {
    expect(folderKey("Report")).not.toBe(folderKey("Reports"));
  });
});
