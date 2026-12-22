// When delayed work runs: the browser's timers in the app, a scheduler the
// test moves by hand in tests, so nothing waits on the wall clock.

/** Runs `run` once `ms` have passed; the returned function cancels it if it has not run. */
export interface Scheduler {
  after(ms: number, run: () => void): () => void;
}

export const BROWSER_SCHEDULER: Scheduler = {
  after: (ms, run) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
};
