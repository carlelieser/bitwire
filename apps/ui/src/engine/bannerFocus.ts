// When the banner goes while it holds focus, focus must not fall to the page (DESIGN, "Focus").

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

function placeFocus(previous: HTMLElement | undefined, region: HTMLElement | null | undefined): { isBack: boolean; on: HTMLElement | null } {
  if (takeFocus(previous)) {
    return { isBack: true, on: previous ?? null };
  }
  const on = [region, firstTabbableOutsideBanner()].find(takeFocus);
  return { isBack: false, on: on ?? null };
}

interface Landing {
  on: HTMLElement | null;
  stop: () => void;
}

// The main region may not be drawn yet (the list after a restart); move on to it once it appears.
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

/** The returned function is called with the banner each time it changes. */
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
