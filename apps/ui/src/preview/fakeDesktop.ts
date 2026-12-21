// The parts of the fake shell that stand for the desktop: the clipboard and
// the notification center, with handles for the console and the scenarios.

import type { ClipboardAccess, ClipboardRead, Pasteboard } from "../clipboard/pasteboard";
import type { NotificationActivation, NotificationPermission, NotificationShell, OsNotification } from "../notify/types";

export interface DesktopPlan {
  clipboardAccess: ClipboardAccess;
  permission: NotificationPermission;
}

export interface FakeDesktop {
  clipboard: Pasteboard;
  notifications: NotificationShell;
  /** Puts text on the clipboard, which moves the change count as another app copying does. */
  copy: (text: string) => void;
  /** What the notification center shows, newest last. */
  shown: OsNotification[];
  /** The person activates a notification, or one of its buttons; `default` is the notification itself. */
  activate: (id: string, action: string) => void;
  /** Whether the person is looking at the window. */
  setAttended: (isAttended: boolean) => void;
  isAttended: () => boolean;
}

export function createFakeDesktop(plan: DesktopPlan, record: (call: string) => void): FakeDesktop {
  let count = 1;
  let text = "";
  let isAttended = true;
  const shown: OsNotification[] = [];
  const listeners = new Set<(activation: NotificationActivation) => void>();
  const clipboard: Pasteboard = {
    changeCount: async () => count,
    read: async (): Promise<ClipboardRead> => (record("clipboard.read"), { kind: "text", text }),
    access: async () => plan.clipboardAccess,
  };
  const notifications: NotificationShell = {
    notify: async (notification) => {
      if (plan.permission === "denied") {
        throw new Error("Notifications are turned off for Bitwire in the system settings.");
      }
      shown.push(notification);
      record(`notify ${notification.title}`);
    },
    onNotificationActivated: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
    notificationPermission: async () => plan.permission,
    openNotificationSettings: async () => record("openNotificationSettings"),
  };
  return {
    clipboard,
    notifications,
    shown,
    copy: (next) => {
      count += 1;
      text = next;
    },
    activate: (id, action) => listeners.forEach((listener) => listener({ id, action })),
    setAttended: (next) => void (isAttended = next),
    isAttended: () => isAttended,
  };
}
