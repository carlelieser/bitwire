// What the Start failed screen offers for each cause (FEATURES §5 "Engine connection").

import type { ToastQueue } from "../components/toasts";
import { message, sentence, type Sentence } from "../i18n";
import type { DefaultStart, Shell } from "../shell";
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

type DefaultSettingsShell = Pick<Shell, "startWithDefaultSettings" | "revealSetAsideSettings">;

/** What a press of **Start with default settings** came to, or why the start failed. */
export type DefaultSettingsOutcome = DefaultStart | { kind: "refused"; cause: string };

/**
 * Starts the engine without `config.toml` unless the shell finds the failed start of `seenGeneration` is no longer its state (#462).
 * A start says so in a toast with **Reveal**; a session another window opened, in a toast with no action (P-148); a newer refusal, by the
 * screen it shows.
 */
export async function startWithDefaultSettings(shell: DefaultSettingsShell, queue: ToastQueue, seenGeneration: number): Promise<DefaultSettingsOutcome> {
  try {
    const started = await shell.startWithDefaultSettings(seenGeneration);
    tellOf(started, shell, queue);
    return started;
  } catch (error) {
    return { kind: "refused", cause: failureOf(error).cause };
  }
}

function tellOf(started: DefaultStart, shell: DefaultSettingsShell, queue: ToastQueue): void {
  if (started.kind === "started") {
    const file = started.savedAs;
    queue.show({ message: defaultSettingsMessage(file), action: { label: message("engine-reveal"), onClick: () => void shell.revealSetAsideSettings(file).catch((error: unknown) => queue.show({ message: String(error) })) } });
  } else if (started.reason === "connected") {
    queue.show({ message: message("engine-started-from-another-window") });
  }
}
