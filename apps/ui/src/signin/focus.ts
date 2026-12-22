// Where focus goes once a sign-in is saved. The alert whose action opened the
// sheet goes away as the job retries, taking the focus with it, so the focus
// moves to the detail pane around it, from where Tab reaches whatever the
// retry leaves.

/** After the sheet's own return of focus, which runs as a task of its own. */
export function keepInPane(opener: Element | null): void {
  setTimeout(() => opener?.closest<HTMLElement>(".detail-pane")?.focus(), 0);
}
