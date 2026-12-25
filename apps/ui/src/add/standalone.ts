// It opens only while the main window is hidden, and the toast lives in the
// main window, so the person hears of the add by notification.

import type { JobView } from "../engine/rpc.gen";
import type { Shell } from "../shell";

export function reportAdded(shell: Pick<Shell, "closeAddWindow" | "notifyAdded">, jobs: JobView[], notice: string | undefined): void {
  void shell.closeAddWindow();
  shell.notifyAdded(
    jobs.map((job) => ({ id: job.id, name: job.name })),
    notice,
  );
}
