// When the connection banner goes with the focus in it, the focus goes back to
// where the person was, else to the window's main region, never to the page
// (DESIGN, "Focus"; P-142).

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

/**
 * Follows the focus for the life of the calling owner. The returned function is called with the banner each time it changes: while the person's focus was last in the banner, or was put back from it, and has fallen to the page, it moves it back.
 */
export function followBannerFocus(mainRegion: () => HTMLElement | null | undefined): (banner: string) => void {
  const active = document.activeElement;
  let previous = active instanceof HTMLElement && active !== document.body ? active : undefined;
  let isWatching = isInBanner(active);
  let isRestoring = false;
  let isShown = false;
  const onFocusIn = (event: FocusEvent) => {
    const target = event.target instanceof HTMLElement ? event.target : undefined;
    const isBannerTarget = isInBanner(target);
    if (target !== undefined && !isBannerTarget && !isShown) {
      previous = target;
    }
    if (!isRestoring) {
      isWatching = isBannerTarget;
    }
  };
  document.addEventListener("focusin", onFocusIn);
  onCleanup(() => document.removeEventListener("focusin", onFocusIn));
  return (banner) => {
    if (isWatching && isFocusLost()) {
      isRestoring = true;
      isWatching = takeFocus(previous) || takeFocus(mainRegion()) || takeFocus(firstTabbableOutsideBanner());
      isRestoring = false;
    }
    isShown = banner !== "none";
    isWatching = isWatching && isShown;
  };
}
