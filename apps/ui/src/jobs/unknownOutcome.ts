// A job action whose connection closed before the engine answered is a
// warning, never a failure, with no retry: a retry could do it twice.

import type { ToastQueue, ToastSpec } from "../components/toasts";
import { isOutcomeUnknown } from "../engine/errors";
import { joinWords, sentence, type Words } from "../i18n";
import { type Lost, LostRun } from "./chunked";

export type ActionDone = "paused" | "resumed" | "removed" | "moved" | "retried" | "redownloaded";

export type NameOf = (id: string) => string | undefined;

export interface JobsAction {
  done?: ActionDone | undefined;
  /** The jobs of the one call whose outcome is unknown: of a long action, its lost run only. */
  ids: readonly string[];
  nameOf?: NameOf | undefined;
  /** How many of a long action's jobs came after the lost run, never sent. */
  unsent?: number;
}

function lostText(action: JobsAction): Words {
  const only = action.ids.length === 1 ? action.ids[0] : undefined;
  const name = only === undefined ? undefined : action.nameOf?.(only);
  if (action.done === undefined || action.ids.length === 0 || (only !== undefined && name === undefined)) {
    return sentence("engine-unknown-outcome");
  }
  return name === undefined ? sentence(`jobs-unknown-${action.done}`, { count: action.ids.length }) : sentence(`jobs-unknown-${action.done}-named`, { name });
}

function text(action: JobsAction): Words {
  const lost = lostText(action);
  const unsent = action.unsent ?? 0;
  return action.done === undefined || unsent === 0 ? lost : joinWords(lost, sentence(`jobs-unsent-${action.done}`, { count: unsent }));
}

export function unknownOutcomeToast(error: unknown, action: JobsAction): ToastSpec | undefined {
  return isOutcomeUnknown(error) ? { message: text(action), severity: "warning" } : undefined;
}

export function failedActionToast(error: unknown, action: JobsAction): ToastSpec | undefined {
  const lost = error instanceof LostRun ? error.lost : { error, ids: action.ids, unsent: 0 };
  return unknownOutcomeToast(lost.error, { ...action, ids: lost.ids, unsent: lost.unsent });
}

export function showIfAny(queue: ToastQueue, toast: ToastSpec | undefined): void {
  if (toast !== undefined) {
    queue.show(toast);
  }
}

export function lostRunToast(lost: Lost | undefined, action: Omit<JobsAction, "ids" | "unsent">): ToastSpec | undefined {
  return lost === undefined ? undefined : unknownOutcomeToast(lost.error, { ...action, ids: lost.ids, unsent: lost.unsent });
}
