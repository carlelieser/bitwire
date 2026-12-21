// The system clipboard as the shell gives it (FEATURES F-1.2).

/** What a read found. */
export type ClipboardRead = { kind: "text"; text: string } | { kind: "none" };

/**
 * Whether Bitwire may look at the clipboard: `blocked` when the system
 * refuses it (macOS, always deny), `focused-only` when it shows the
 * clipboard to a focused window only (Wayland without a data-control
 * protocol).
 */
export type ClipboardAccess = "allowed" | "blocked" | "focused-only";

export interface Pasteboard {
  /** A number the system changes whenever the clipboard changes. Reading it shows nothing. */
  changeCount(): Promise<number>;
  /** The text on the clipboard. On macOS it reads only when the system says a link is there, so the paste alert stays quiet. */
  read(): Promise<ClipboardRead>;
  access(): Promise<ClipboardAccess>;
}
