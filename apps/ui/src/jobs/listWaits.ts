// What waits for the job list's read from the top under way to bring its
// first page: the check of the jobs events touched meanwhile, which must not
// run against an order that is not the read's own (FEATURES §5 "Reading the
// list").

export class ReadWaits {
  /** Runs once the read under way brings its first page. */
  private onRead: (() => void) | null = null;

  /** Runs `run` once the read under way brings its first page, in place of what was to run then. */
  whenRead(run: () => void): void {
    this.onRead = run;
  }

  /** A page came; `isAwaitingPage` says whether the read under way still lacks its first. */
  paged(isAwaitingPage: boolean): void {
    const run = this.onRead;
    if (run !== null && !isAwaitingPage) {
      this.onRead = null;
      run();
    }
  }
}
