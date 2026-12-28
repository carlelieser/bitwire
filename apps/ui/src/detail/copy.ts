// Copy actions confirm with a toast (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import { message, sentence, withoutMarks } from "../i18n";

export type WriteText = (text: string) => Promise<void>;

const systemWrite: WriteText = (text) => navigator.clipboard.writeText(text);

export function copier(write: WriteText = systemWrite, queue: ToastQueue = toasts) {
  return async (text: string, what: string): Promise<void> => {
    try {
      await write(withoutMarks(text));
    } catch (error: unknown) {
      queue.show({ message: sentence("detail-copy-failed", { what, reason: reasonOf(error) }) });
      return;
    }
    queue.show({ message: message("detail-copied", { what }) });
  };
}
