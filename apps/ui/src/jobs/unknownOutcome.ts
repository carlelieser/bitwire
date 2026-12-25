// A job action whose connection closed before the engine answered (P-122,
// FEATURES §5.1 "Feedback"): a warning that it may or may not have been
// done, never a failure, and with no retry, which could do it twice.

import type { ToastQueue, ToastSpec } from "../components/toasts";
import { isOutcomeUnknown } from "../engine/errors";
import { joinWords, sentence, type Words } from "../i18n";
import { type Lost, LostRun } from "./chunked";

/** What the action would have done, one message each. */
export type ActionDone = "paused" | "resumed" | "removed" | "moved" | "retried" | "redownloaded";

/** A job's name by id, from the list the action was taken in. */
export type NameOf = (id: string) => string | undefined;

/** An action on jobs: what it would have done, if it has words of its own, and the jobs it was for. */
export interface JobsAction {
  done?: ActionDone | undefined;
  /** The jobs of the one call whose outcome is unknown: of a long action, its lost run only (P4). */
  ids: readonly string[];
  nameOf?: NameOf | undefined;
  /** How many of a long action's jobs came after the lost run, never sent. */
  unsent?: number;
}

/** What the toast says of the lost call; with no ids, or one whose name is gone, it says only that it can't tell. */
function lostText(action: JobsAction): Words {
  const only = action.ids.length === 1 ? action.ids[0] : undefined;
  const name = only === undefined ? undefined : action.nameOf?.(only);
  if (action.done === undefined || action.ids.length === 0 || (only !== undefined && name === undefined)) {
    return sentence("engine-unknown-outcome");
  }
  return name === undefined ? sentence(`jobs-unknown-${action.done}`, { count: action.ids.length }) : sentence(`jobs-unknown-${action.done}-named`, { name });
}

/** The lost call's text, then the jobs never sent, which were certainly not done. */
function text(action: JobsAction): Words {
  const lost = lostText(action);
  const unsent = action.unsent ?? 0;
  return action.done === undefined || unsent === 0 ? lost : joinWords(lost, sentence(`jobs-unsent-${action.done}`, { count: unsent }));
}

/** The warning toast for an action whose outcome is unknown; `undefined` when `error` is any other failure. */
export function unknownOutcomeToast(error: unknown, action: JobsAction): ToastSpec | undefined {
  return isOutcomeUnknown(error) ? { message: text(action), severity: "warning" } : undefined;
}

/** As [`unknownOutcomeToast`] for an action that failed: of a long one whose first run was lost, that run and the jobs after it. */
export function failedActionToast(error: unknown, action: JobsAction): ToastSpec | undefined {
  const lost = error instanceof LostRun ? error.lost : { error, ids: action.ids, unsent: 0 };
  return unknownOutcomeToast(lost.error, { ...action, ids: lost.ids, unsent: lost.unsent });
}

/** Shows `toast`, when there is one. */
export function showIfAny(queue: ToastQueue, toast: ToastSpec | undefined): void {
  if (toast !== undefined) {
    queue.show(toast);
  }
}

/** The warning toast for the run a long action lost after others were answered; `undefined` when it lost none. */
export function lostRunToast(lost: Lost | undefined, action: Omit<JobsAction, "ids" | "unsent">): ToastSpec | undefined {
  return lost === undefined ? undefined : unknownOutcomeToast(lost.error, { ...action, ids: lost.ids, unsent: lost.unsent });
}
