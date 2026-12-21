// The notifier of a window: the person's switches decide which events speak.

import { createNotifier } from "../notify/notifier";
import type { NotificationKind, NotificationShell } from "../notify/types";
import type { ClientSettingsStore } from "../settings/client";

/** The client setting that switches each event's notification. */
const SWITCHES: Record<NotificationKind, "notifyFinished" | "notifyFailed" | "notifyAdded" | "notifyClipboard"> = {
  finished: "notifyFinished",
  failed: "notifyFailed",
  added: "notifyAdded",
  clipboard: "notifyClipboard",
};

export function createClientNotifier(shell: NotificationShell, client: ClientSettingsStore) {
  return createNotifier({
    shell,
    isOn: (kind) => client.settings()[SWITCHES[kind]],
    newId: () => crypto.randomUUID(),
  });
}
