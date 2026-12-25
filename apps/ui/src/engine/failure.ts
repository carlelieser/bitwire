// What the Start failed screen offers for each cause (FEATURES §5 "Engine connection").

import type { ToastQueue } from "../components/toasts";
import { message, sentence, type Sentence } from "../i18n";
import type { Shell } from "../shell";
import { type Failure, failureOf } from "./connection";
import type { EndedBy, FailureReason } from "./transport";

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

/** The cause in one sentence: the shell's, or the catalogue's for an engine that keeps stopping, which has none (P-152). */
export function failureMessage(failure: Failure): string {
  if (failure.reason !== "engineKeepsStopping") {
    return failure.cause;
  }
  return message(failure.hasCrashReport === true ? "engine-keeps-stopping-crash-report" : "engine-keeps-stopping");
}

/** The detail line under an engine that keeps stopping: how its last session ended, for whoever the person asks for help; none when the shell could not tell (P-152). */
export function lastStop(endedBy: EndedBy | undefined): Sentence | undefined {
  if (endedBy?.kind === "exit") {
    // A string, so the code shows as the system gives it, with no grouping.
    return sentence("engine-last-stop-exit", { code: String(endedBy.code) });
  }
  if (endedBy?.kind === "signal") {
    return sentence("engine-last-stop-signal", { signal: endedBy.signal });
  }
  return undefined;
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
