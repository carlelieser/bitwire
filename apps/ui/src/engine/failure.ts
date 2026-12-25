// What the Start failed screen offers for each cause (FEATURES §5 "Engine connection").

import type { ToastQueue } from "../components/toasts";
import { message, sentence, type Sentence } from "../i18n";
import type { Shell } from "../shell";
import { failureOf } from "./connection";
import type { FailureReason } from "./transport";

export type StartAction = "restart" | "startWithDefaultSettings" | "checkForUpdates";

export interface StartActionSpec {
  id: StartAction;
  label: string;
}

/** Each action's label, read when the screen draws so it is in the window's language. */
const LABELS: Readonly<Record<StartAction, () => string>> = {
  restart: () => message("engine-restart"),
  startWithDefaultSettings: () => message("engine-start-with-default-settings"),
  checkForUpdates: () => message("engine-check-for-updates"),
};

/** Restart is there unless the data is newer than this version, where only an update helps; an invalid `config.toml` adds starting without it. */
const OFFERED: Readonly<Partial<Record<FailureReason, readonly StartAction[]>>> = {
  newerData: ["checkForUpdates"],
  invalidConfiguration: ["restart", "startWithDefaultSettings"],
};

export function startActions(reason: FailureReason | undefined): StartActionSpec[] {
  const offered = (reason === undefined ? undefined : OFFERED[reason]) ?? ["restart"];
  return offered.map((id) => ({ id, label: LABELS[id]() }));
}

export function defaultSettingsMessage(file: string): Sentence {
  return sentence("engine-started-with-default-settings", { file });
}

/** Starts the engine without `config.toml`; says so in a toast with **Reveal**. Returns why it failed, if it did. */
export async function startWithDefaultSettings(shell: Pick<Shell, "startWithDefaultSettings" | "revealSetAsideSettings">, queue: ToastQueue): Promise<string | undefined> {
  try {
    const file = await shell.startWithDefaultSettings();
    queue.show({ message: defaultSettingsMessage(file), action: { label: message("engine-reveal"), onClick: () => void shell.revealSetAsideSettings(file).catch((error: unknown) => queue.show({ message: String(error) })) } });
    return undefined;
  } catch (error) {
    return failureOf(error).cause;
  }
}
