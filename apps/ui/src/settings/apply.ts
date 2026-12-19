// Client settings wired to this window: stored, applied to the page, and
// kept in step with the app's other windows.

import { createEffect, onCleanup } from "solid-js";

import type { Shell } from "../shell";
import { applyTo, type ClientSettingsStore, createClientSettings } from "./client";

export function createClientSettingsFor(shell: Shell): ClientSettingsStore {
  const client = createClientSettings({ storage: localStorage, announce: () => shell.announceClientSettings() });
  onCleanup(shell.onClientSettings(client.reload));
  createEffect(() => applyTo(document.documentElement.dataset, client.settings()));
  createEffect(() => shell.applySettings(client.settings()));
  return client;
}
