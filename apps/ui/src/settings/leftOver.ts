import { createResource, createSignal } from "solid-js";

import type { Shell } from "../shell";
import { message } from "../i18n";

export interface LeftOver {
  found: string;
  readFrom: string;
}

const DISMISSED = "left-over-config-dismissed";

export function leftOverText(leftOver: LeftOver): string {
  return message("settings-left-over", { found: leftOver.found, readFrom: leftOver.readFrom });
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
