import { afterEach, describe, expect, it, vi } from "vitest";

import { refused } from "../preview/refusals";
import { retentionRefusal } from "./retention";

const range = { unit: "days", min: 1, max: 36_500 } as const;
const tooLarge = () => refused({ kind: "invalid_input", field: "history.retention", rule: { name: "tooLarge", range } }, "history.retention too large");

describe("the words for a refused retention range", () => {
  afterEach(() => vi.restoreAllMocks());

  it("writes the bounds in the system's number format", () => {
    vi.spyOn(Number.prototype, "toLocaleString").mockImplementation(function (this: number, ...locales: unknown[]) {
      return locales.length > 0 ? `${this}` : `<${this}>`;
    });

    expect(retentionRefusal(tooLarge())).toBe("Enter a number of days from <1> to <36500>.");
  });
});
