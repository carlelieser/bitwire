// What the window says when a command left some of the selection as it was
// (FEATURES §5 "Messages").

import type { ToastQueue } from "../components/toasts";

/** "Couldn't pause 3 of 12 downloads."; nothing when the command skipped none. */
export function showSkipped(queue: ToastQueue, verb: string, skipped: number, total: number): void {
  if (skipped === 0) {
    return;
  }
  const what = total === 1 ? "the download" : `${skipped.toLocaleString()} of ${total.toLocaleString()} downloads`;
  queue.show({ message: `Couldn't ${verb} ${what}.` });
}
