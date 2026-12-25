// When the connection banner goes with the focus in it, the focus goes back to
// the last element the person focused outside it, else to the window's main
// region, never to the page (DESIGN, "Focus"; P-142, P-145).

import { onCleanup } from "solid-js";

const BANNER = ".bw-banner";
const TABBABLE = "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

function isInBanner(element: Element | null | undefined): boolean {
  return element?.closest(BANNER) != null;
}

function takeFocus(element: HTMLElement | null | undefined): boolean {
  if (element == null || !element.isConnected || isInBanner(element)) {
    return false;
  }
  element.focus();
  return document.activeElement === element;
}

function isFocusLost(): boolean {
  const active = document.activeElement;
  return active === null || active === document.body || !active.isConnected;
}

function firstTabbableOutsideBanner(): HTMLElement | null {
  return [...document.querySelectorAll<HTMLElement>(TABBABLE)].find((element) => !isInBanner(element)) ?? null;
}

/** The last element the person focused outside the banner, if it still takes focus; else the main region; else the first thing that does. `on` is where the focus is now, null when nowhere. */
function placeFocus(previous: HTMLElement | undefined, region: HTMLElement | null | undefined): { isBack: boolean; on: HTMLElement | null } {
  if (takeFocus(previous)) {
    return { isBack: true, on: previous ?? null };
  }
  const on = [region, firstTabbableOutsideBanner()].find(takeFocus);
  return { isBack: false, on: on ?? null };
}

interface Landing {
  /** Where the focus was put: the main region, or the first thing that could take it; null when nothing could. */
  on: HTMLElement | null;
  stop: () => void;
}

/**
 * The focus was put somewhere short of the region it is bound for, which may
 * not be drawn yet (the list after a restart, a small window's field). When
 * that region appears, and the focus is still where it was put, it moves on,
 * once (P-145). The person moving the focus ends the wait.
 */
function waitForRegion(mainRegion: () => HTMLElement | null | undefined, on: HTMLElement | null, moveTo: (region: HTMLElement) => void): Landing {
  const observer = new MutationObserver(() => {
    const region = mainRegion();
    if (region == null || region === on) {
      return;
    }
    observer.disconnect();
    if (on === null ? isFocusLost() : document.activeElement === on) {
      moveTo(region);
    }
  });
  observer.observe(document.body, { childList: true, subtree: true });
  return { on, stop: () => observer.disconnect() };
}

/**
 * Follows the focus for the life of the calling owner. The returned function is called with the banner each time it changes: while the person's focus was last in the banner, or was put back from it, and has fallen to the page, it moves it to the last element focused outside the banner, else to the main region (P-145).
 */
export function followBannerFocus(mainRegion: () => HTMLElement | null | undefined): (banner: string) => void {
  const active = document.activeElement;
  let previous = active instanceof HTMLElement && active !== document.body ? active : undefined;
  let isWatching = isInBanner(active);
  let isRestoring = false;
  let landing: Landing | undefined;
  const moveTo = (region: HTMLElement) => {
    isRestoring = true;
    takeFocus(region);
    isRestoring = false;
  };
  const onFocusIn = (event: FocusEvent) => {
    const target = event.target instanceof HTMLElement ? event.target : undefined;
    const isBannerTarget = isInBanner(target);
    if (target !== undefined && !isBannerTarget) {
      previous = target;
    }
    if (!isRestoring) {
      isWatching = isBannerTarget;
      landing?.stop();
    }
  };
  document.addEventListener("focusin", onFocusIn);
  onCleanup(() => (document.removeEventListener("focusin", onFocusIn), landing?.stop()));
  const restore = () => {
    isRestoring = true;
    const placed = placeFocus(previous, mainRegion());
    isRestoring = false;
    landing?.stop();
    landing = placed.isBack ? undefined : waitForRegion(mainRegion, placed.on, moveTo);
    return placed.on !== null;
  };
  return (banner) => {
    if (isWatching && isFocusLost()) {
      isWatching = restore();
    }
    isWatching = isWatching && banner !== "none";
  };
}
