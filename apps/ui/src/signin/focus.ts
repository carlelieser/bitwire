import type { Scheduler } from "../engine/scheduler";

// The alert whose action opened the sheet goes away as the job retries, taking
// the focus with it, so focus moves to the detail pane, from where Tab reaches
// whatever the retry leaves.

/** After the sheet's own return of focus, which runs as a task of its own. */
export function keepInPane(opener: Element | null, scheduler: Scheduler): void {
  scheduler.after(0, () => opener?.closest<HTMLElement>(".detail-pane")?.focus());
}
