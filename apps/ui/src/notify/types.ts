// What the shell tells of OS notifications and the clipboard monitor, which
// it runs itself (FEATURES F-1.2, §5 "Settings").

/**
 * What the system lets Bitwire do: `unknown` until the person was asked,
 * `unreported` where the system does not say (Linux), `screenOnly` where
 * notifications show but can be answered only while on the screen (Windows,
 * Bitwire run as administrator).
 */
export type NotificationPermission = "granted" | "denied" | "unknown" | "unreported" | "screenOnly";

/**
 * Whether Bitwire may look at the clipboard: `blocked` when the system
 * refuses it (macOS, always deny), `focused-only` when it shows the
 * clipboard to a focused window only (Wayland without a data-control
 * protocol).
 */
export type ClipboardAccess = "allowed" | "blocked" | "focused-only";

/** A link the clipboard monitor offers. */
export interface CopiedLink {
  /** The address as copied. */
  url: string;
  filename: string;
  host: string;
}

/** A job the add window added, for the "Added" notification. */
export interface AddedJob {
  id: string;
  name: string;
}
