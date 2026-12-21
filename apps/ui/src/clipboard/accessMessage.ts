// What the system's limit on the clipboard says under the Settings switch (FEATURES F-1.2).

import type { ClipboardAccess } from "../notify/types";
import type { Asked } from "../settings/asked";

const BLOCKED = "macOS is blocking Bitwire from reading the clipboard. Allow it in System Settings → Privacy & Security.";
const FOCUSED_ONLY = "Your desktop only lets Bitwire see the clipboard while its window is focused.";

/** What the system's answer about the clipboard comes to for the person, if anything. */
export function accessMessage(access: Asked<ClipboardAccess>): { kind: "warning" | "note"; text: string } | undefined {
  if (access.kind === "failed") {
    return { kind: "warning", text: `Bitwire can't tell whether it may read the clipboard: ${access.reason}` };
  }
  if (access.kind === "waiting") {
    return undefined;
  }
  if (access.value === "blocked") {
    return { kind: "warning", text: BLOCKED };
  }
  return access.value === "focused-only" ? { kind: "note", text: FOCUSED_ONLY } : undefined;
}
