// How the standalone add window reports an add (FEATURES §5 "Add dialog"). It
// opens only while the main window is hidden, so it closes and the person
// hears of the jobs, and of rows left out or options a skipped duplicate did not take, by
// notification; the toast lives in the main window.

import type { JobView } from "../engine/rpc.gen";
import type { Shell } from "../shell";

export function reportAdded(shell: Pick<Shell, "closeAddWindow" | "notifyAdded">, jobs: JobView[], notice: string | undefined): void {
  void shell.closeAddWindow();
  shell.notifyAdded(
    jobs.map((job) => ({ id: job.id, name: job.name })),
    notice,
  );
}
