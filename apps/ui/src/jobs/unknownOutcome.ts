// A job action whose connection closed before the engine answered (P-122,
// FEATURES §5.1 "Feedback"): a warning that it may or may not have been
// done, never a failure, and with no retry, which could do it twice.

import type { ToastSpec } from "../components/toasts";
import { isOutcomeUnknown } from "../engine/errors";
import { message } from "../i18n";

/** What the action would have done, one message each. */
export type ActionDone = "paused" | "resumed" | "removed" | "moved" | "retried";

const MESSAGES: Readonly<Record<ActionDone, string>> = {
  paused: "jobs-unknown-paused",
  resumed: "jobs-unknown-resumed",
  removed: "jobs-unknown-removed",
  moved: "jobs-unknown-moved",
  retried: "jobs-unknown-retried",
};

/** A job's name by id, from the list the action was taken in. */
export type NameOf = (id: string) => string | undefined;

/** An action on jobs: what it would have done, if it has words of its own, and the jobs it was for. */
export interface JobsAction {
  done?: ActionDone | undefined;
  ids: readonly string[];
  nameOf?: NameOf | undefined;
}

/** What the toast says of the action; with no ids, or one whose name is gone, it says only that it can't tell. */
function text(action: JobsAction): string {
  const only = action.ids.length === 1 ? action.ids[0] : undefined;
  const name = only === undefined ? undefined : action.nameOf?.(only);
  if (action.done === undefined || action.ids.length === 0 || (only !== undefined && name === undefined)) {
    return message("engine-unknown-outcome");
  }
  return message(MESSAGES[action.done], { count: action.ids.length, name: name ?? "" });
}

/** The warning toast for an action whose outcome is unknown; `undefined` when `error` is any other failure. */
export function unknownOutcomeToast(error: unknown, action: JobsAction): ToastSpec | undefined {
  return isOutcomeUnknown(error) ? { message: text(action), severity: "warning" } : undefined;
}
