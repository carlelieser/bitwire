import { describe, expect, it } from "vitest";

import type { JobAction } from "./actions";
import { whileConnected } from "./hooks";

describe("whileConnected", () => {
  const run = (isDimmed: boolean, action: JobAction) => {
    const seen: string[] = [];
    whileConnected(() => isDimmed, (done, ids) => seen.push(`${done} ${ids.join()}`))(action, ["a"]);
    return seen;
  };

  it("runs every action while the engine is connected", () => {
    expect(run(false, "pause")).toEqual(["pause a"]);
  });

  it("drops engine actions while the list is dimmed", () => {
    expect(run(true, "pause")).toEqual([]);
    expect(run(true, "remove")).toEqual([]);
    expect(run(true, "restart")).toEqual([]);
  });

  it("still opens and reveals files while dimmed", () => {
    expect(run(true, "open")).toEqual(["open a"]);
    expect(run(true, "reveal")).toEqual(["reveal a"]);
  });
});
