// The update the shell has found, as every window shows it (FEATURES §5
// "Updates").

import { createSignal, onCleanup } from "solid-js";

import { reasonOf } from "../engine/errors";
import { message, sentence, type Words } from "../i18n";
import type { Shell } from "../shell";

export type UpdateStatus =
  | { kind: "idle" | "unavailable" | "checking" | "upToDate" }
  | { kind: "downloading"; version: string; received: number; total: number | null }
  | { kind: "ready"; version: string }
  | { kind: "failed"; cause: string };

/** The result text under **Check now**; `undefined` before any check. */
export function resultText(status: UpdateStatus): Words | undefined {
  switch (status.kind) {
    case "idle":
    case "failed":
      return undefined;
    case "unavailable":
      return message("update-unavailable");
    case "checking":
      return message("update-checking");
    case "upToDate":
      return message("update-up-to-date");
    case "downloading":
      return downloadText(status);
    case "ready":
      return sentence("update-ready", { version: status.version });
  }
}

/** "Downloading Bitwire {version}…", with the whole percentage received once the size is known. */
function downloadText(status: Extract<UpdateStatus, { kind: "downloading" }>): Words {
  const { total, version } = status;
  if (total === null || total <= 0) return sentence("update-downloading", { version });
  return sentence("update-downloading-share", { version, done: Math.min(100, Math.floor((status.received * 100) / total)) / 100 });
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
    (error: unknown) => setRefusal(reasonOf(error)),
  );
  const attempt = async (action: () => Promise<void>) => {
    setRefusal(undefined);
    try {
      await action();
    } catch (error) {
      setRefusal(reasonOf(error));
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
