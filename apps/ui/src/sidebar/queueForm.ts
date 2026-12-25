// The queue sheet's fields (FEATURES §5 "Sidebar"): name, concurrency,
// folder, and speed limit, checked as the engine checks them.

import { isAbsoluteFolder } from "../add/model";
import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { QueueCreateParams, QueueUpdateParams, QueueView } from "../engine/rpc.gen";
import { plain, sentence, type Words } from "../i18n";
import { limitRefusal } from "../limits/refusal";
import { checkRate, type RateDraft, rateDraftOf } from "../limits/rateDraft";
import { folderWords } from "../settings/folderRefusal";
import { wholeNumber } from "../settings/values";

export const MAX_NAME_CHARS = 64;
export const CONCURRENCY = { min: 1, max: 32 } as const;
/** A new queue runs as many jobs at once as the Default queue starts with. */
export const NEW_CONCURRENCY = 3;

export interface QueueDraft {
  name: string;
  concurrency: string;
  /** Blank uses the default folder. */
  folder: string;
  /** Off for a queue with no limit of its own. */
  limit: RateDraft;
}

export interface DraftProblems {
  name?: Words;
  concurrency?: string;
  folder?: string;
  limit?: string;
}

/** What the sheet starts with: the queue's values, or a new queue's. */
export function draftOf(queue: QueueView | undefined): QueueDraft {
  if (queue === undefined) {
    return { name: "", concurrency: String(NEW_CONCURRENCY), folder: "", limit: rateDraftOf(null) };
  }
  return { name: queue.name, concurrency: String(queue.maxActive), folder: queue.directory ?? "", limit: rateDraftOf(queue.downloadLimit) };
}

function nameProblem(name: string, others: readonly QueueView[]): Words | undefined {
  const trimmed = name.trim();
  if (trimmed === "") {
    return "Enter a name.";
  }
  if ([...trimmed].length > MAX_NAME_CHARS) {
    return `Use at most ${MAX_NAME_CHARS} characters.`;
  }
  const existing = others.find((queue) => queue.name.toLowerCase() === trimmed.toLowerCase());
  return existing === undefined ? undefined : sentence("sidebar-queue-name-taken", { name: existing.name });
}

/** Why each field can't be saved; `others` are the queues besides the one edited. */
export function draftProblems(draft: QueueDraft, others: readonly QueueView[]): DraftProblems {
  const concurrency = wholeNumber(draft.concurrency, CONCURRENCY.min, CONCURRENCY.max);
  const isFolderValid = draft.folder.trim() === "" || isAbsoluteFolder(draft.folder);
  return {
    name: nameProblem(draft.name, others),
    concurrency: "problem" in concurrency ? plain(concurrency.problem) : undefined,
    folder: isFolderValid ? undefined : "Enter a full folder path.",
    limit: limitProblem(draft.limit),
  };
}

function limitProblem(limit: RateDraft): string | undefined {
  const checked = checkRate(limit);
  return "problem" in checked ? checked.problem : undefined;
}

/** Bytes per second the valid draft sets, `null` for no limit. */
function limitValue(limit: RateDraft): number | null {
  const checked = checkRate(limit);
  return "value" in checked ? checked.value : null;
}

export function canSave(problems: DraftProblems): boolean {
  return Object.values(problems).every((problem) => problem === undefined);
}

/** The number the stepper counts from; the last valid one while the text is not. */
export function concurrencyValue(text: string, fallback: number): number {
  const checked = wholeNumber(text, CONCURRENCY.min, CONCURRENCY.max);
  return "value" in checked ? checked.value : fallback;
}

/** `queue.create` for a valid draft. */
export function createParams(draft: QueueDraft): QueueCreateParams {
  const folder = draft.folder.trim();
  const downloadLimit = limitValue(draft.limit);
  return { name: draft.name.trim(), maxActive: Number(draft.concurrency.trim()), ...(folder === "" ? {} : { directory: folder }), ...(downloadLimit === null ? {} : { downloadLimit }) };
}

/** `queue.update` with only the fields that changed; a cleared folder or limit is sent as `null`. */
export function updateParams(queue: QueueView, draft: QueueDraft): QueueUpdateParams {
  const name = draft.name.trim();
  const maxActive = Number(draft.concurrency.trim());
  const folder = draft.folder.trim();
  const isFolderChanged = folder !== (queue.directory ?? "");
  const downloadLimit = limitValue(draft.limit);
  return {
    id: queue.id,
    ...(name === queue.name ? {} : { name }),
    ...(maxActive === queue.maxActive ? {} : { maxActive }),
    ...(isFolderChanged ? { directory: folder === "" ? null : folder } : {}),
    ...(downloadLimit === (queue.downloadLimit ?? null) ? {} : { downloadLimit }),
  };
}

/** Where a refused save is shown: the limit field for a refused queue limit, the folder field for a refused folder, in the words of its rule, the sheet otherwise. */
export function saveRefusal(error: unknown): { field: "limit" | "folder" | "sheet"; text: Words } {
  const folder = folderWords(error);
  if (folder !== undefined) {
    return { field: "folder", text: folder };
  }
  const text = limitRefusal(error);
  if (text !== undefined && engineData(error)?.field === "downloadLimit") {
    return { field: "limit", text };
  }
  return { field: "sheet", text: text ?? reasonOf(error) };
}

/** The sheet's alert when the engine refuses the save: "Bitwire couldn't save the queue: {reason}." */
export function saveFailure(reason: string): string {
  return `Bitwire couldn't save the queue: ${endSentence(reason)}`;
}
