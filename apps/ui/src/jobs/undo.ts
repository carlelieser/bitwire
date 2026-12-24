// Undo on the toasts after Remove and Clear completed (FEATURES §5.1
// "Confirmation dialogs"): the engine brings the rows back, and the files it
// can from the Trash.

import { toasts, type ToastQueue, type ToastSpec } from "../components/toasts";
import type { EngineApi } from "../engine/rpc.gen";
import { EngineError, reasonOf } from "../engine/errors";
import { UNDO } from "../components/undoKey";

/** "Bitwire couldn't bring back 1 file from the Trash.", and so on for more. */
export function notBroughtBack(count: number): string {
  const files = count === 1 ? "1 file" : `${count} files`;
  return `Bitwire couldn't bring back ${files} from the Trash.`;
}

/** Brings back what one removal took; a toast tells what could not be done. */
export async function undoRemoval(api: EngineApi, undo: string, queue: ToastQueue = toasts): Promise<void> {
  try {
    const { filesNotRestored, filesNotRestoredCount, remainingCount, error } = await api.jobRestore({ undo });
    const missing = filesNotRestoredCount ?? filesNotRestored.length;
    if (missing > 0) {
      queue.show({ message: notBroughtBack(missing) });
    }
    if ((remainingCount ?? 0) > 0) {
      // The rest stay removed under the same Undo, which can bring them back.
      const reason = error === undefined ? "some downloads didn't come back" : reasonOf(new EngineError(error));
      queue.show({ message: `Bitwire couldn't undo: ${reason}`, action: { label: UNDO, onClick: () => void undoRemoval(api, undo, queue) } });
    }
  } catch (error) {
    queue.show({ message: `Bitwire couldn't undo: ${reasonOf(error)}` });
  }
}

/** The toast confirming a removal, with **Undo** when the engine can take it back. */
export function removedToast(api: EngineApi, message: string, undo: string | undefined, queue: ToastQueue = toasts): ToastSpec {
  if (undo === undefined) {
    return { message };
  }
  return { message, action: { label: UNDO, onClick: () => void undoRemoval(api, undo, queue) } };
}
