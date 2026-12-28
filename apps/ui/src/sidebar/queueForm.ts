import { isAbsoluteFolder } from "../add/model";
import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { QueueCreateParams, QueueUpdateParams, QueueView } from "../engine/rpc.gen";
import { message, plain, sentence, type Words } from "../i18n";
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

export function draftOf(queue: QueueView | undefined): QueueDraft {
  if (queue === undefined) {
    return { name: "", concurrency: String(NEW_CONCURRENCY), folder: "", limit: rateDraftOf(null) };
  }
  return { name: queue.name, concurrency: String(queue.maxActive), folder: queue.directory ?? "", limit: rateDraftOf(queue.downloadLimit) };
}

function nameProblem(name: string, others: readonly QueueView[]): Words | undefined {
  const trimmed = name.trim();
  if (trimmed === "") {
    return message("sidebar-queue-name-required");
  }
  if ([...trimmed].length > MAX_NAME_CHARS) {
    return message("sidebar-queue-name-too-long", { max: MAX_NAME_CHARS });
  }
  const existing = others.find((queue) => queue.name.toLowerCase() === trimmed.toLowerCase());
  return existing === undefined ? undefined : sentence("sidebar-queue-name-taken", { name: existing.name });
}

export function draftProblems(draft: QueueDraft, others: readonly QueueView[]): DraftProblems {
  const concurrency = wholeNumber(draft.concurrency, CONCURRENCY.min, CONCURRENCY.max);
  const isFolderValid = draft.folder.trim() === "" || isAbsoluteFolder(draft.folder);
  return {
    name: nameProblem(draft.name, others),
    concurrency: "problem" in concurrency ? plain(concurrency.problem) : undefined,
    folder: isFolderValid ? undefined : message("sidebar-queue-folder-not-full"),
    limit: limitProblem(draft.limit),
  };
}

function limitProblem(limit: RateDraft): string | undefined {
  const checked = checkRate(limit);
  return "problem" in checked ? checked.problem : undefined;
}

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

export function saveFailure(reason: string): string {
  return message("sidebar-queue-save-failed", { reason: endSentence(reason) });
}
