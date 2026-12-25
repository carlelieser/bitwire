// One info toast for each refused file, in whichever window is mounted and shown.

import { onCleanup } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import { message, sentence } from "../i18n";
import { bounded } from "../plugins/text";
import type { Shell } from "../shell";
import { keep } from "../text/invisible";

/** The most characters of a name a toast shows: NTFS and SMB names are at most 255, so a real file's is never cut. */
export const NAME_LIMIT = 255;

export function showStartRefusals(shell: Pick<Shell, "onStartRefused" | "onStartEmpty" | "onStartElsewhere" | "onStartNotUnicode">, queue: ToastQueue = toasts): void {
  onCleanup(shell.onStartRefused((names) => names.forEach((name) => queue.show({ message: sentence("add-file-not-on-this-computer", { name: refusedName(name) }) }))));
  onCleanup(shell.onStartEmpty((names) => names.forEach((name) => queue.show({ message: sentence("add-list-has-no-links", { name: shownName(name) }) }))));
  onCleanup(shell.onStartElsewhere((names) => names.forEach((name) => queue.show({ message: sentence("add-list-all-elsewhere", { name: shownName(name) }) }))));
  onCleanup(shell.onStartNotUnicode((counts) => counts.forEach((count) => queue.show({ message: sentence("add-files-not-unicode", { count }) }))));
}

/** The shell sends no name when it doesn't decode cleanly, and "A file passed to Bitwire" takes its place. */
function refusedName(name: string): string {
  return name === "" ? message("add-file-passed-to-bitwire") : shownName(name);
}

/** A name from a link can hold control and direction characters, and be long. */
function shownName(name: string): string {
  return bounded(keep(name), NAME_LIMIT, keep);
}
