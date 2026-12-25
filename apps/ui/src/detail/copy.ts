// Copy actions confirm with a toast (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import { reasonOf } from "../engine/errors";
import { withoutMarks } from "../i18n";

export type WriteText = (text: string) => Promise<void>;

const systemWrite: WriteText = (text) => navigator.clipboard.writeText(text);

/** Copies the text, which never carries a direction mark (P-125); a toast says what was copied, or what could not be. */
export function copier(write: WriteText = systemWrite, queue: ToastQueue = toasts) {
  return async (text: string, what: string): Promise<void> => {
    try {
      await write(withoutMarks(text));
    } catch (error: unknown) {
      queue.show({ message: `Couldn't copy the ${what}: ${reasonOf(error)}` });
      return;
    }
    queue.show({ message: `Copied ${what}` });
  };
}
