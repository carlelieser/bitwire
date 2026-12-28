// Undo on the toasts after Remove and Clear completed (FEATURES §5.1
// "Confirmation dialogs"): the engine brings the rows back, and the files it
// can from the Trash.

import { toasts, type ToastQueue, type ToastSpec } from "../components/toasts";
import type { EngineApi } from "../engine/rpc.gen";
import { EngineError, reasonOf } from "../engine/errors";
import { undoLabel } from "../components/undoKey";
import { message } from "../i18n";

export function notBroughtBack(count: number): string {
  return count === 1 ? message("jobs-not-brought-back-one") : message("jobs-not-brought-back-many", { count });
}

export async function undoRemoval(api: EngineApi, undo: string, queue: ToastQueue = toasts): Promise<void> {
  try {
    const { filesNotRestored, filesNotRestoredCount, remainingCount, error } = await api.jobRestore({ undo });
    const missing = filesNotRestoredCount ?? filesNotRestored.length;
    if (missing > 0) {
      queue.show({ message: notBroughtBack(missing) });
    }
    if ((remainingCount ?? 0) > 0) {
      // The rest stay removed under the same Undo, which can bring them back.
      const reason = error === undefined ? message("jobs-undo-no-reason") : reasonOf(new EngineError(error));
      queue.show({ message: reason === "some downloads didn't come back" ? message("jobs-undo-failed-no-reason") : message("jobs-undo-failed", { reason }), action: { label: undoLabel(), onClick: () => void undoRemoval(api, undo, queue) } });
    }
  } catch (error) {
    queue.show({ message: message("jobs-undo-failed", { reason: reasonOf(error) }) });
  }
}

export function removedToast(api: EngineApi, message: string, undo: string | undefined, queue: ToastQueue = toasts): ToastSpec {
  if (undo === undefined) {
    return { message };
  }
  return { message, action: { label: undoLabel(), onClick: () => void undoRemoval(api, undo, queue) } };
}
