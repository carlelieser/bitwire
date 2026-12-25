import { describe, expect, it } from "vitest";

import { createBackoff } from "./retry";

describe("createBackoff", () => {
  it("waits 1 s, then doubles up to 30 s, and stays there", () => {
    const next = createBackoff();

    expect(Array.from({ length: 8 }, next)).toEqual([1000, 2000, 4000, 8000, 16_000, 30_000, 30_000, 30_000]);
  });
});
