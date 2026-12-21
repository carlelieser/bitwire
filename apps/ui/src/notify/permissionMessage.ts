// What the system allows of notifications, as the alert above the switches
// says it (FEATURES §5 "Settings").

import type { Asked } from "../settings/asked";
import type { NotificationPermission } from "./types";

export const PERMISSION_TEXTS = {
  denied: "Notifications are turned off for Bitwire in the system settings, so none will appear while the window is hidden.",
  unknown: "The system will ask whether Bitwire may show notifications the first time one is due.",
  failed: (why: string) => `Bitwire can't tell whether it may show notifications: ${why}`,
} as const;

/** The alert for the system's answer; none when it allows all, does not say, or has not answered yet. */
export function permissionMessage(permission: Asked<NotificationPermission>): { severity: "info" | "warning"; text: string } | undefined {
  if (permission.kind === "failed") {
    return { severity: "warning", text: PERMISSION_TEXTS.failed(permission.reason) };
  }
  if (permission.kind === "waiting") {
    return undefined;
  }
  switch (permission.value) {
    case "denied":
      return { severity: "warning", text: PERMISSION_TEXTS.denied };
    case "unknown":
      return { severity: "info", text: PERMISSION_TEXTS.unknown };
    default:
      return undefined;
  }
}
