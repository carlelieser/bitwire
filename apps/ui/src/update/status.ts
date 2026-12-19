// The update the shell has found, as every window shows it (FEATURES §5
// "Updates").

import { createSignal, onCleanup } from "solid-js";

import { reason } from "../add/model";
import type { Shell } from "../shell";

export type UpdateStatus =
  | { kind: "idle" | "unavailable" | "checking" | "upToDate" }
  | { kind: "downloading" | "ready"; version: string }
  | { kind: "failed"; cause: string };

/** The result text under **Check now**; `undefined` before any check. */
export function resultText(status: UpdateStatus): string | undefined {
  switch (status.kind) {
    case "idle":
    case "failed":
      return undefined;
    case "unavailable":
      return "This build doesn't get updates.";
    case "checking":
      return "Checking for updates…";
    case "upToDate":
      return "Bitwire is up to date.";
    case "downloading":
      return `Downloading Bitwire ${status.version}…`;
    case "ready":
      return `Bitwire ${status.version} is ready. It installs the next time Bitwire starts.`;
  }
}

/** Whether **Check now** would start anything. */
export function canCheck(status: UpdateStatus): boolean {
  return status.kind === "idle" || status.kind === "upToDate" || status.kind === "failed";
}

export function createUpdates(shell: Pick<Shell, "updateStatus" | "onUpdateStatus" | "checkForUpdate" | "installUpdate">) {
  const [status, setStatus] = createSignal<UpdateStatus>({ kind: "idle" });
  const [refusal, setRefusal] = createSignal<string>();
  let hasNews = false;
  const receive = (next: UpdateStatus) => {
    hasNews = true;
    setStatus(next);
  };
  onCleanup(shell.onUpdateStatus(receive));
  // An event that overtook the answer is newer than it.
  shell.updateStatus().then(
    (first) => hasNews || setStatus(first),
    (error: unknown) => setRefusal(reason(error)),
  );
  const attempt = async (action: () => Promise<void>) => {
    setRefusal(undefined);
    try {
      await action();
    } catch (error) {
      setRefusal(reason(error));
    }
  };
  const failure = () => {
    const current = status();
    return current.kind === "failed" ? current.cause : undefined;
  };
  return {
    status,
    /** Why the last check or install asked for here came to nothing. */
    refusal,
    /** Why the last check or install came to nothing. */
    problem: () => refusal() ?? failure(),
    check: () => attempt(() => shell.checkForUpdate()),
    /** Restarts the app; comes back only when that failed. */
    install: () => attempt(() => shell.installUpdate()),
  };
}

export type Updates = ReturnType<typeof createUpdates>;
