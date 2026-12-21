import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createRetryClock, watchWhile } from "./retryClock";

describe("retry clock", () => {
  let seconds = 0;
  const read = () => seconds;

  beforeEach(() => {
    vi.useFakeTimers();
    seconds = 100;
  });

  afterEach(() => vi.useRealTimers());

  it("does not tick until something watches", () => {
    createRetryClock(read);

    expect(vi.getTimerCount()).toBe(0);
  });

  it("ticks once a second while watched, for any number of watchers", () => {
    const clock = createRetryClock(read);
    const first = clock.watch();
    const second = clock.watch();

    seconds = 101;
    vi.advanceTimersByTime(1000);

    expect(clock.now()).toBe(101);
    expect(vi.getTimerCount()).toBe(1);
    first();
    expect(vi.getTimerCount()).toBe(1);
    second();
  });

  it("stops when the last watcher leaves, and starts again fresh", () => {
    const clock = createRetryClock(read);
    clock.watch()();

    expect(vi.getTimerCount()).toBe(0);
    seconds = 500;
    const stop = clock.watch();
    expect(clock.now()).toBe(500);
    stop();
  });

  it("watches only while a job is waiting", () => {
    const clock = createRetryClock(read);
    const [isWaiting, setWaiting] = createSignal(false);
    const dispose = createRoot((done) => {
      watchWhile(isWaiting, clock);
      return done;
    });
    expect(vi.getTimerCount()).toBe(0);

    setWaiting(true);
    expect(vi.getTimerCount()).toBe(1);
    setWaiting(false);
    expect(vi.getTimerCount()).toBe(0);

    setWaiting(true);
    dispose();
    expect(vi.getTimerCount()).toBe(0);
  });
});
