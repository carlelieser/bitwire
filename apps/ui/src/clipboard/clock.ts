// The time the clipboard monitor works by, so a test can move it.

export interface Clock {
  /** Milliseconds since an origin that never changes. */
  now: () => number;
  /** Calls `run` every `ms` until the returned function is called. */
  every: (ms: number, run: () => void | Promise<void>) => () => void;
}

export const systemClock: Clock = {
  now: () => Date.now(),
  every: (ms, run) => {
    const handle = setInterval(() => void run(), ms);
    return () => clearInterval(handle);
  },
};
