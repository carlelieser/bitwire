// Setup for `*.dom.test.tsx`: time is fake in every test, and what a test
// rendered is unmounted after it.

import { cleanup } from "@solidjs/testing-library";
import { afterEach, beforeEach, vi } from "vitest";

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});
