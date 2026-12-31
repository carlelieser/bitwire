// What the Start failed screen offers for each cause (FEATURES §5 "Engine connection").

import type { ToastQueue } from "../components/toasts";
import { message, sentence, type Sentence } from "../i18n";
import type { DefaultStart, Shell } from "../shell";
import { type Failure, failureOf } from "./connection";
import type { EndedBy, FailureReason } from "./transport";

export type StartAction = "restart" | "startWithDefaultSettings" | "checkForUpdates" | "restoreBackup";

export interface StartActionSpec {
  id: StartAction;
  label: string;
}

// Read when the screen draws so the label is in the window's language.
const LABELS: Readonly<Record<StartAction, () => string>> = {
  restart: () => message("engine-restart"),
  startWithDefaultSettings: () => message("engine-start-with-default-settings"),
  checkForUpdates: () => message("engine-check-for-updates"),
  restoreBackup: () => message("engine-restore-backup"),
};

/** Newer data can only be fixed by an update; the default is Restart alone. */
const OFFERED: Readonly<Partial<Record<FailureReason, readonly StartAction[]>>> = {
  newerData: ["checkForUpdates"],
  invalidConfiguration: ["restart", "startWithDefaultSettings"],
  migrationFailed: ["restart", "restoreBackup"],
};

export function startActions(reason: FailureReason | undefined): StartActionSpec[] {
  const offered = (reason === undefined ? undefined : OFFERED[reason]) ?? ["restart"];
  return offered.map((id) => ({ id, label: LABELS[id]() }));
}

/** An engine that keeps stopping has no shell cause, so the catalogue words it. */
export function failureMessage(failure: Failure): string {
  if (failure.reason !== "engineKeepsStopping") {
    return failure.cause;
  }
  return message(failure.hasCrashReport === true ? "engine-keeps-stopping-crash-report" : "engine-keeps-stopping");
}

export function lastStop(endedBy: EndedBy | undefined): Sentence | undefined {
  if (endedBy?.kind === "exit") {
    // A string, so the code shows with no digit grouping.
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

type DefaultSettingsShell = Pick<Shell, "startWithDefaultSettings" | "revealSetAsideSettings">;

export type DefaultSettingsOutcome = DefaultStart | { kind: "refused"; cause: string };

/** Does nothing if the shell no longer holds the failed start of `seenGeneration` (#462). */
export async function startWithDefaultSettings(shell: DefaultSettingsShell, queue: ToastQueue, seenGeneration: number): Promise<DefaultSettingsOutcome> {
  try {
    const started = await shell.startWithDefaultSettings(seenGeneration);
    tellOf(started, shell, queue);
    return started;
  } catch (error) {
    return { kind: "refused", cause: failureOf(error).cause };
  }
}

export async function restoreBackup(shell: Pick<Shell, "restoreBackup">, seenGeneration: number): Promise<{ kind: "started" } | { kind: "skipped"; reason: "connected" | "newerRefusal" } | { kind: "refused"; cause: string }> {
  try {
    return await shell.restoreBackup(seenGeneration);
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
