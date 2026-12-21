// Posting OS notifications: the person's switch per event, one listener for
// every activation, and one word when the system refuses.

import { onCleanup } from "solid-js";

import { toasts as windowToasts, type ToastQueue } from "../components/toasts";
import { reason } from "../add/model";
import type { NotificationContent, NotificationKind, NotificationShell } from "./types";

export interface NotifierDeps {
  shell: NotificationShell;
  /** Whether the person wants notifications for this event. */
  isOn: (kind: NotificationKind) => boolean;
  newId: () => string;
  toasts?: ToastQueue;
}

/** What to do when the person activates the notification: `action` is a button's id, or `default`. */
export type Activated = (action: string) => void;

export function createNotifier(deps: NotifierDeps) {
  const waiting = new Map<string, Activated>();
  let hasComplained = false;
  onCleanup(
    deps.shell.onNotificationActivated(({ id, action }) => {
      const activated = waiting.get(id);
      waiting.delete(id);
      activated?.(action);
    }),
  );
  const complain = (error: unknown) => {
    if (!hasComplained) {
      hasComplained = true;
      (deps.toasts ?? windowToasts).show({ message: `Bitwire couldn't show a notification: ${reason(error)}` });
    }
  };
  return {
    /** Shows the notification unless its switch is off; `onActivated` runs for a `report` effect. */
    post: async (kind: NotificationKind, content: NotificationContent, onActivated?: Activated): Promise<void> => {
      if (!deps.isOn(kind)) {
        return;
      }
      const id = deps.newId();
      if (onActivated !== undefined) {
        waiting.set(id, onActivated);
        forgetOldest(waiting);
      }
      try {
        await deps.shell.notify({ ...content, id });
      } catch (error) {
        waiting.delete(id);
        complain(error);
      }
    },
  };
}

/** Notifications nobody activates are kept only so long. */
const MAX_WAITING = 100;

function forgetOldest(waiting: Map<string, Activated>): void {
  const [oldest] = waiting.keys();
  if (waiting.size > MAX_WAITING && oldest !== undefined) {
    waiting.delete(oldest);
  }
}

export type Notifier = ReturnType<typeof createNotifier>;

/** Whether the person is looking at this window: it is shown and has the focus. */
export function isAttended(page: Pick<Document, "visibilityState" | "hasFocus">): boolean {
  return page.visibilityState === "visible" && page.hasFocus();
}
