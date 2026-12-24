import { describe, expect, it } from "vitest";
import { waitFor, WaitTimeout } from "./wait.ts";

describe("waitFor", () => {
  it("keeps polling past undefined and null, and returns the first value", async () => {
    const answers = [undefined, null, false];
    expect(await waitFor("third answer", 1_000, async () => answers.shift())).toBe(false);
  });

  it("names the condition when the bound passes", async () => {
    await expect(waitFor("never", 150, async () => null)).rejects.toThrow(new WaitTimeout("waited 150 ms for: never"));
  });
});
