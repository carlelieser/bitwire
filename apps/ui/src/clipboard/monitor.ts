// The clipboard monitor (FEATURES F-1.2): looks at the clipboard only while
// the setting is on and only when the system's change count has moved.

import type { Clock } from "./clock";
import { type CopiedLink, copiedLinks } from "./links";
import { linksToOffer, type OfferChecks } from "./offers";
import type { ClipboardAccess, Pasteboard } from "./pasteboard";

/** Short enough for an offer to show within 500 ms of the copy. */
export const POLL_MS = 250;

export interface MonitorDeps {
  pasteboard: Pasteboard;
  clock: Clock;
  isEnabled: () => boolean;
  extensions: () => readonly string[];
  /** Whether this window has the focus. */
  isFocused: () => boolean;
  checks: OfferChecks;
  offer: (links: CopiedLink[]) => void;
  /** Called once when the clipboard cannot be read, and again after it worked in between. */
  onFailure: (error: unknown) => void;
}

/** Starts watching; the returned function stops it. */
export function startClipboardMonitor(deps: MonitorDeps): () => void {
  let lastCount: number | undefined;
  let access: ClipboardAccess | undefined;
  let isBusy = false;
  let hasFailed = false;
  const look = async () => {
    access ??= await deps.pasteboard.access();
    if (access === "blocked" || (access === "focused-only" && !deps.isFocused())) {
      return;
    }
    const count = await deps.pasteboard.changeCount();
    if (lastCount === undefined || lastCount === count) {
      lastCount = count;
      return;
    }
    const copied = await deps.pasteboard.read();
    lastCount = count;
    const found = copied.kind === "text" ? linksToOffer(copiedLinks(copied.text, deps.extensions()), deps.checks) : [];
    if (found.length > 0) {
      deps.offer(found);
    }
  };
  const tick = async () => {
    if (!deps.isEnabled()) {
      lastCount = undefined;
      access = undefined;
      return;
    }
    if (isBusy) {
      return;
    }
    isBusy = true;
    try {
      await look();
      hasFailed = false;
    } catch (error) {
      if (!hasFailed) {
        hasFailed = true;
        deps.onFailure(error);
      }
    } finally {
      isBusy = false;
    }
  };
  return deps.clock.every(POLL_MS, tick);
}
