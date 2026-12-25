import { createEffect, onCleanup } from "solid-js";

import { message } from "../i18n";
import type { Shell } from "../shell";
import { applyTo, type ClientSettingsStore, createClientSettings } from "./client";

const wired = new WeakSet<Shell>();

/** Once per shell: a JSX prop that calls this would otherwise make a second store at every read. */
export function createClientSettingsFor(shell: Shell): ClientSettingsStore {
  if (wired.has(shell)) {
    throw new Error(message("settings-made-twice"));
  }
  wired.add(shell);
  onCleanup(() => wired.delete(shell));
  const client = createClientSettings({ storage: localStorage, announce: () => shell.announceClientSettings() });
  onCleanup(shell.onClientSettings(client.reload));
  createEffect(() => applyTo(document.documentElement.dataset, client.settings()));
  createEffect(() => shell.applySettings(client.settings()));
  return client;
}
