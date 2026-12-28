// What the system allows of notifications, as the alert above the switches
// says it (FEATURES §5 "Settings").

import { message } from "../i18n";
import type { Asked } from "../settings/asked";
import type { NotificationPermission } from "./types";

export function permissionMessage(permission: Asked<NotificationPermission>): { severity: "info" | "warning"; text: string } | undefined {
  if (permission.kind === "failed") {
    return { severity: "warning", text: message("notify-permission-failed", { why: permission.reason }) };
  }
  if (permission.kind === "waiting") {
    return undefined;
  }
  switch (permission.value) {
    case "denied":
      return { severity: "warning", text: message("notify-permission-denied") };
    case "unknown":
      return { severity: "info", text: message("notify-permission-unknown") };
    case "screenOnly":
      return { severity: "info", text: message("notify-permission-screen-only") };
    default:
      return undefined;
  }
}
