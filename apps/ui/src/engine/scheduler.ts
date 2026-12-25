// Tests swap in a hand-moved scheduler so nothing waits on the wall clock.

/** The returned function cancels the work if it has not run. */
export interface Scheduler {
  after(ms: number, run: () => void): () => void;
}

export const BROWSER_SCHEDULER: Scheduler = {
  after: (ms, run) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
};
