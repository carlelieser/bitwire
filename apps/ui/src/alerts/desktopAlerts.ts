// What the main window shows for the shell's clipboard monitor and OS
// notifications, which the shell runs itself so they work while the window
// is hidden (FEATURES F-1.2): the toast for a copied link while the person
// looks at the window, and the toasts for what failed, and for what was not added when the system
// would not say so.

import { onCleanup } from "solid-js";

import { toasts as windowToasts, type ToastQueue } from "../components/toasts";
import { type Words, message, sentence } from "../i18n";
import type { CopiedLink } from "../notify/types";
import type { Shell } from "../shell";

export interface AlertsDeps {
  shell: Pick<Shell, "onClipboardOffer" | "onClipboardFailed" | "onNotificationRefused" | "onNotices">;
  /** What a paste does with this text: the add dialog, or quick add. */
  add: (text: string) => void;
  toasts?: ToastQueue;
}

/** "Copied link: {filename} · {host}", or "Copied {n} links". */
export function copiedLinksToast(links: readonly CopiedLink[]): Words {
  const [first] = links;
  return links.length === 1 && first !== undefined ? sentence("alerts-copied-link", { filename: first.filename, host: first.host }) : sentence("alerts-copied-links", { count: links.length });
}

export function createDesktopAlerts(deps: AlertsDeps): void {
  const queue = deps.toasts ?? windowToasts;
  const offer = (links: CopiedLink[]) => {
    const text = links.map((link) => link.url).join("\n");
    queue.show({ message: copiedLinksToast(links), action: { label: message("alerts-download"), onClick: () => deps.add(text) } });
  };
  onCleanup(deps.shell.onClipboardOffer(offer));
  onCleanup(deps.shell.onClipboardFailed((cause) => queue.show({ message: sentence("alerts-clipboard-unreadable", { cause }) })));
  onCleanup(deps.shell.onNotices((notices) => notices.forEach((message) => queue.show({ message }))));
  onCleanup(deps.shell.onNotificationRefused((cause) => queue.show({ message: sentence("alerts-notification-failed", { cause }) })));
}
