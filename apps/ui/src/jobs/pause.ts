// The wait before a search is read (FEATURES §5 "Job list"): typing has to
// pause, and a steady run of keystrokes or events cannot hold the read off for
// ever.

/** The pause after the last keystroke or event before the engine is asked (FEATURES §5 "Job list"). */
export const SEARCH_DEBOUNCE_MS = 150;

/** The longest a read waits for that pause to hold, so a steady stream of events cannot starve it. */
export const SEARCH_MAX_WAIT_MS = 1_000;

export class Pause {
  private readonly run: () => void;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private maxWait: ReturnType<typeof setTimeout> | undefined;

  constructor(run: () => void) {
    this.run = run;
  }

  /** Runs after the pause, and at the latest `SEARCH_MAX_WAIT_MS` after the first call that began a wait. */
  restart(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.fire(), SEARCH_DEBOUNCE_MS);
    this.maxWait ??= setTimeout(() => this.fire(), SEARCH_MAX_WAIT_MS);
  }

  cancel(): void {
    clearTimeout(this.timer);
    clearTimeout(this.maxWait);
    this.maxWait = undefined;
  }

  private fire(): void {
    this.cancel();
    this.run();
  }
}
