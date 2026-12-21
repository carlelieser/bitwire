// What the system's limit on the clipboard says under the Settings switch (FEATURES F-1.2).

import type { ClipboardAccess } from "../notify/types";

const BLOCKED = "macOS is blocking Bitwire from reading the clipboard. Allow it in System Settings → Privacy & Security.";
const FOCUSED_ONLY = "Your desktop only lets Bitwire see the clipboard while its window is focused.";

/** What the system's refusal to show the clipboard comes to for the person, if anything. */
export function accessMessage(access: ClipboardAccess | undefined): { kind: "warning" | "note"; text: string } | undefined {
  if (access === "blocked") {
    return { kind: "warning", text: BLOCKED };
  }
  return access === "focused-only" ? { kind: "note", text: FOCUSED_ONLY } : undefined;
}
