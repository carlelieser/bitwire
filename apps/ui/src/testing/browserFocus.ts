// jsdom keeps the focus on a button that becomes disabled; a browser drops it
// to the page body. A test that cares where the focus goes calls this.

import { afterEach, beforeEach } from "vitest";

/** For the tests of the calling `describe`: a focused element that gets the `disabled` attribute loses the focus, as in a browser. */
export function useBrowserFocus(): void {
  let observer: MutationObserver | undefined;
  beforeEach(() => {
    observer = new MutationObserver((records) => {
      for (const record of records) {
        const target = record.target;
        if (target instanceof HTMLElement && target === document.activeElement && target.hasAttribute("disabled")) {
          target.blur();
        }
      }
    });
    observer.observe(document.body, { attributes: true, attributeFilter: ["disabled"], subtree: true });
  });
  afterEach(() => observer?.disconnect());
}
