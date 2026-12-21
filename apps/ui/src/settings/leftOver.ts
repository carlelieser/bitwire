// A `config.toml` the engine no longer reads (FEATURES §5 "Settings"),
// until the user dismisses the notice for good.

import { createResource, createSignal } from "solid-js";

import type { Shell } from "../shell";

/** What the shell found; `found` is the file, `readFrom` where the engine looks. */
export interface LeftOver {
  found: string;
  readFrom: string;
}

const DISMISSED = "left-over-config-dismissed";

export function leftOverText(leftOver: LeftOver): string {
  return `Bitwire no longer reads ${leftOver.found}. It reads ${leftOver.readFrom}: move your settings file there to use it.`;
}

export function createLeftOver(shell: Pick<Shell, "leftOverSettings">, storage: Pick<Storage, "getItem" | "setItem">) {
  const [isDismissed, setDismissed] = createSignal(storage.getItem(DISMISSED) === "true");
  const [found] = createResource(() => shell.leftOverSettings());
  return {
    /** The file to tell about; `undefined` when there is none or it was dismissed. */
    notice: () => (isDismissed() ? undefined : (found() ?? undefined)),
    dismiss: () => {
      storage.setItem(DISMISSED, "true");
      setDismissed(true);
    },
  };
}
