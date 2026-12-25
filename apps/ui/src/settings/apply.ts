// Client settings wired to this window: stored, applied to the page, and
// kept in step with the app's other windows.

import { createEffect, onCleanup } from "solid-js";

import type { Shell } from "../shell";
import { applyTo, type ClientSettingsStore, createClientSettings } from "./client";

const wired = new WeakSet<Shell>();

/** Once per window: a second store for the same shell, while the first lives, is made by reading a JSX prop that calls this, which makes one at every read. */
export function createClientSettingsFor(shell: Shell): ClientSettingsStore {
  if (wired.has(shell)) {
    throw new Error("Client settings were made twice for one shell: make the store once, then pass it on.");
  }
  wired.add(shell);
  onCleanup(() => wired.delete(shell));
  const client = createClientSettings({ storage: localStorage, announce: () => shell.announceClientSettings() });
  onCleanup(shell.onClientSettings(client.reload));
  createEffect(() => applyTo(document.documentElement.dataset, client.settings()));
  createEffect(() => shell.applySettings(client.settings()));
  return client;
}
