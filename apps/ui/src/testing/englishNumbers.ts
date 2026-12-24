// Pins the number format the Keep history texts are written in, so a test that expects "36,500" does not depend on the machine's locale.

import { afterEach, beforeEach, type MockInstance, vi } from "vitest";

/** Makes `toLocaleString()` without arguments format as en-US during each test of the file. */
export function formatNumbersInEnglish(): void {
  let spy: MockInstance | undefined;
  beforeEach(() => {
    spy = vi.spyOn(Number.prototype, "toLocaleString").mockImplementation(function (this: number) {
      return new Intl.NumberFormat("en-US").format(this);
    });
  });
  afterEach(() => spy?.mockRestore());
}
