// What the system's limit on the clipboard says under the Settings switch (FEATURES F-1.2).

import { message } from "../i18n";
import type { ClipboardAccess } from "../notify/types";
import type { Asked } from "../settings/asked";

export function accessMessage(access: Asked<ClipboardAccess>): { kind: "warning" | "note"; text: string } | undefined {
  if (access.kind === "failed") {
    return { kind: "warning", text: message("clipboard-unreadable", { reason: access.reason }) };
  }
  if (access.kind === "waiting") {
    return undefined;
  }
  if (access.value === "blocked") {
    return { kind: "warning", text: message("clipboard-blocked") };
  }
  return access.value === "focused-only" ? { kind: "note", text: message("clipboard-focused-only") } : undefined;
}
