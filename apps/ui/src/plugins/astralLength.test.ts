// A field's value is at most 4,096 characters counted as Unicode scalar
// values (PLUGINS §7.5, A-138), as the engine counts them, so the dialog and
// the engine agree on astral characters, two UTF-16 units each.

import { describe, expect, it } from "vitest";

import { fieldOf } from "./decodeFields";
import type { Field } from "./schema";
import { checkValue } from "./validate";

const EMOJI = "\u{1F600}";

function stringField(): Field {
  const read = fieldOf({ id: "token", label: "Token", type: "string" }, "field");
  if (read === undefined) {
    throw new Error("the string field was refused");
  }
  return read;
}

describe("a string value of astral characters", () => {
  it("takes 4,096 emoji", () => {
    expect(checkValue(stringField(), EMOJI.repeat(4_096))).toBeUndefined();
  });

  it("refuses 4,097 emoji", () => {
    expect(checkValue(stringField(), EMOJI.repeat(4_097))).toEqual({ kind: "tooLong", max: 4_096 });
  });
});
