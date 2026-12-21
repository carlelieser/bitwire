// Copy actions confirm with a toast (FEATURES §5 "Messages").

import { toasts, type ToastQueue } from "../components/toasts";
import { describe as describeError } from "../jobs/failure";

export type WriteText = (text: string) => Promise<void>;

const systemWrite: WriteText = (text) => navigator.clipboard.writeText(text);

/** Copies the text; a toast says what was copied, or what could not be. */
export function copier(write: WriteText = systemWrite, queue: ToastQueue = toasts) {
  return async (text: string, what: string): Promise<void> => {
    try {
      await write(text);
    } catch (error: unknown) {
      queue.show({ message: `Couldn't copy the ${what}: ${describeError(error)}` });
      return;
    }
    queue.show({ message: `Copied ${what}` });
  };
}
