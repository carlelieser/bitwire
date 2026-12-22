// How a tab that reads once tries again after a failed read: after the first
// delay, then twice that, doubling up to the last (FEATURES §5 "Detail pane").

export const RETRY_FIRST_MS = 1_000;
export const RETRY_LAST_MS = 30_000;

/** The delay before each next try; every call returns the one after the last. */
export function createBackoff(): () => number {
  let delay = RETRY_FIRST_MS;
  return () => {
    const current = delay;
    delay = Math.min(delay * 2, RETRY_LAST_MS);
    return current;
  };
}
