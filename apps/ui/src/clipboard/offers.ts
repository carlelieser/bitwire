// When a copied link is offered (FEATURES F-1.2): not twice within ten
// minutes, and not when it is already a job.

import type { CopiedLink } from "./links";

export const REOFFER_MS = 10 * 60 * 1000;

/** The links offered lately, and when. */
export function createOfferLedger(now: () => number) {
  const offeredAt = new Map<string, number>();
  const isRecent = (url: string): boolean => {
    const at = offeredAt.get(url);
    return at !== undefined && now() - at < REOFFER_MS;
  };
  return {
    isRecent,
    /** Remembers `urls` as offered now, and forgets those whose time is up. */
    record: (urls: readonly string[]) => {
      for (const url of [...offeredAt.keys()]) {
        if (!isRecent(url)) {
          offeredAt.delete(url);
        }
      }
      urls.forEach((url) => offeredAt.set(url, now()));
    },
  };
}

export type OfferLedger = ReturnType<typeof createOfferLedger>;

export interface OfferChecks {
  ledger: OfferLedger;
  /** Whether a job already has this link as its input. */
  isJob: (url: string) => boolean;
}

/** The links worth offering now, which are then counted as offered; none when there is nothing to say. */
export function linksToOffer(links: readonly CopiedLink[], checks: OfferChecks): CopiedLink[] {
  const fresh = links.filter((link) => !checks.ledger.isRecent(link.url) && !checks.isJob(link.url));
  checks.ledger.record(fresh.map((link) => link.url));
  return fresh;
}
