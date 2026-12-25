// Files a start of the app was given that aren't on a drive of this
// computer, and lists of links with no link in them, which Bitwire didn't
// open (FEATURES F-1.3): one info toast each,
// as the toasts' own rule stacks them, in whichever window is mounted and
// shown: the main window, Start failed, or the add dialog's own window.

import { onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import { sentence } from "../i18n";
import { bounded } from "../plugins/text";
import type { Shell } from "../shell";
import { keep } from "../text/invisible";

/** The most characters of a name a toast shows: NTFS and SMB names are at most 255, so a real file's is never cut. */
export const NAME_LIMIT = 255;

/** Shows a toast for each name the shell holds now and each it sends later, until the window is gone. */
export function showStartRefusals(shell: Pick<Shell, "onStartRefused" | "onStartEmpty">, queue: ToastQueue = toasts): void {
  onCleanup(shell.onStartRefused((names) => names.forEach((name) => queue.show({ message: sentence("add-file-not-on-this-computer", { name: shownName(name) }) }))));
  onCleanup(shell.onStartEmpty((names) => names.forEach((name) => queue.show({ message: sentence("add-list-has-no-links", { name: shownName(name) }) }))));
}

/** A name from a link can hold control and direction characters, and be long: the invisible-character rule removes the first, and the cut ends with `…`. */
function shownName(name: string): string {
  return bounded(keep(name), NAME_LIMIT, keep);
}
