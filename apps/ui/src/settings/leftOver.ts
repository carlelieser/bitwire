import { createResource, createSignal } from "solid-js";

import type { Shell } from "../shell";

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
    notice: () => (isDismissed() ? undefined : (found() ?? undefined)),
    dismiss: () => {
      storage.setItem(DISMISSED, "true");
      setDismissed(true);
    },
  };
}
