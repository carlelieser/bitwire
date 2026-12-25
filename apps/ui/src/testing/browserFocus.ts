// jsdom keeps the focus on a button that becomes disabled, or on an element
// that leaves the page; a browser drops it to the page body. A test that cares
// where the focus goes calls this.

import { afterEach, beforeEach } from "vitest";

function isFocusedAndDisabled(record: MutationRecord): boolean {
  const target = record.target;
  return record.type === "attributes" && target instanceof HTMLElement && target === document.activeElement && target.hasAttribute("disabled");
}

function hasRemovedFocus(record: MutationRecord): boolean {
  const active = document.activeElement;
  return active !== null && [...record.removedNodes].some((node) => node.contains(active));
}

/** For the tests of the calling `describe`: a focused element that gets the `disabled` attribute, or is removed, loses the focus, as in a browser. */
export function useBrowserFocus(): void {
  let observer: MutationObserver | undefined;
  beforeEach(() => {
    observer = new MutationObserver((records) => {
      if (records.some((record) => isFocusedAndDisabled(record) || hasRemovedFocus(record))) {
        (document.activeElement as HTMLElement | null)?.blur();
      }
    });
    observer.observe(document.body, { attributes: true, attributeFilter: ["disabled"], childList: true, subtree: true });
  });
  afterEach(() => observer?.disconnect());
}
