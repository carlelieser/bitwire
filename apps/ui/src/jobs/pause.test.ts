import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Pause, SEARCH_DEBOUNCE_MS, SEARCH_MAX_WAIT_MS } from "./pause";

describe("Pause", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("runs once, after the pause, however many restarts came", () => {
    const run = vi.fn();
    const pause = new Pause(run);

    pause.restart();
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS - 1);
    pause.restart();
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS - 1);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    vi.advanceTimersByTime(SEARCH_MAX_WAIT_MS);

    expect(run).toHaveBeenCalledTimes(1);
  });

  it("runs at the latest the longest wait after the first restart, however steadily restarts come", () => {
    const run = vi.fn();
    const pause = new Pause(run);
    const gap = SEARCH_DEBOUNCE_MS - 50;

    for (let elapsed = 0; elapsed + gap < SEARCH_MAX_WAIT_MS; elapsed += gap) {
      pause.restart();
      vi.advanceTimersByTime(gap);
    }
    pause.restart();
    const lastGap = SEARCH_MAX_WAIT_MS - gap * Math.floor(SEARCH_MAX_WAIT_MS / gap);
    vi.advanceTimersByTime(lastGap > 0 ? lastGap - 1 : gap - 1);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);

    expect(run).toHaveBeenCalledTimes(1);
  });

  it("starts a new wait after it ran", () => {
    const run = vi.fn();
    const pause = new Pause(run);
    pause.restart();
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);

    pause.restart();
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);

    expect(run).toHaveBeenCalledTimes(2);
  });

  it("runs nothing once cancelled", () => {
    const run = vi.fn();
    const pause = new Pause(run);
    pause.restart();

    pause.cancel();
    vi.advanceTimersByTime(SEARCH_MAX_WAIT_MS * 2);

    expect(run).not.toHaveBeenCalled();
  });
});
