// What the Start failed screen offers for each cause (FEATURES §5 "Engine connection").

import type { ToastQueue } from "../components/toasts";
import type { Shell } from "../shell";
import { failureOf } from "./connection";
import type { FailureReason } from "./transport";

export type StartAction = "restart" | "startWithDefaultSettings" | "checkForUpdates";

export interface StartActionSpec {
  id: StartAction;
  label: string;
}

const RESTART: StartActionSpec = { id: "restart", label: "Restart engine" };
const DEFAULT_SETTINGS: StartActionSpec = { id: "startWithDefaultSettings", label: "Start with default settings" };

const CHECK_FOR_UPDATES: StartActionSpec = { id: "checkForUpdates", label: "Check for updates" };

/** Restart is there unless the data is newer than this version, where only an update helps; an invalid `config.toml` adds starting without it. */
export function startActions(reason: FailureReason | undefined): StartActionSpec[] {
  if (reason === "newerData") {
    return [CHECK_FOR_UPDATES];
  }
  return reason === "invalidConfiguration" ? [RESTART, DEFAULT_SETTINGS] : [RESTART];
}

export function defaultSettingsMessage(file: string): string {
  return `Started with default settings. Your previous settings were saved as ${file}.`;
}

/** Starts the engine without `config.toml`; says so in a toast with **Reveal**. Returns why it failed, if it did. */
export async function startWithDefaultSettings(shell: Pick<Shell, "startWithDefaultSettings" | "revealSetAsideSettings">, queue: ToastQueue): Promise<string | undefined> {
  try {
    const file = await shell.startWithDefaultSettings();
    queue.show({ message: defaultSettingsMessage(file), action: { label: "Reveal", onClick: () => void shell.revealSetAsideSettings(file).catch((error: unknown) => queue.show({ message: String(error) })) } });
    return undefined;
  } catch (error) {
    return failureOf(error).cause;
  }
}
