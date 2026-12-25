// Text the shell holds for the add dialog: from the tray, the Dock icon, or
// anything else outside the window (FEATURES §5 "Add dialog").

import { onCleanup } from "solid-js";

import { toasts } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import type { AddText, Shell } from "../shell";

type Source = Pick<Shell, "onAddDownload" | "takeAddText">;

/**
 * Calls `receive` with the text each request brings, even when it is empty:
 * a request to open the dialog is a request. Text that waited for this window
 * to start is received once it is there, if there is any.
 */
export function receiveAddRequests(shell: Source, receive: (text: string, isFromStart: boolean) => void): void {
  const take = (isRequested: boolean) =>
    shell.takeAddText().then(
      ({ text, isFromStart }: AddText) => (isRequested || text !== "") && receive(text, isFromStart),
      (error: unknown) => toasts.show({ message: `Bitwire couldn't open the add dialog: ${reasonOf(error)}` }),
    );
  onCleanup(shell.onAddDownload(() => void take(true)));
  void take(false);
}
