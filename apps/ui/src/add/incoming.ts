import { onCleanup } from "solid-js";

import { toasts } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import { message } from "../i18n";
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
      (error: unknown) => toasts.show({ message: message("add-dialog-open-failed", { reason: reasonOf(error) }) }),
    );
  onCleanup(shell.onAddDownload(() => void take(true)));
  void take(false);
}
