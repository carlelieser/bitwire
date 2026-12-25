// Files a start of the app was given on another host, which Bitwire didn't
// open (FEATURES F-1.3): one info toast each, as the toasts' own rule
// stacks them.

import { onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import { message } from "../i18n";
import type { Shell } from "../shell";

/** Shows a toast for each name the shell holds now and each it sends later, until the window is gone. */
export function showStartRefusals(shell: Pick<Shell, "onStartRefused">, queue: ToastQueue = toasts): void {
  onCleanup(shell.onStartRefused((names) => names.forEach((name) => queue.show({ message: message("add-network-file", { name }) }))));
}
