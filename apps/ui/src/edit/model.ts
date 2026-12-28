// FEATURES §5 "Job editor".

import { isAbsoluteFolder } from "../add/model";
import { AUTOMATIC } from "../category/match";
import { categoryPlace, categoryRefused } from "../category/refusal";
import { readChecksum, trimEdge } from "../checksum/text";
import { fullSentence } from "../engine/dataFolder";
import { endSentence, engineData, reasonOf } from "../engine/errors";
import type { EngineApi, JobUpdateParams, JobView } from "../engine/rpc.gen";
import { type Words, message } from "../i18n";
import { formatSize, type SizeBase } from "../jobs/format";
import { failureWords } from "../request/credentials";
import type { HeaderRow } from "../request/model";
import { type FieldRefusal, type OptionField, placeOf, refusalAt, type SignInPart } from "../request/refusal";
import { folderWords } from "../settings/folderRefusal";

export type Field = "name" | "folder" | "queue" | "category" | "checksum";

export type Draft = Partial<Record<Field, string>>;

/** One job has all the fields, a finished one only its category; several have only those that make sense for every job. */
export function fieldsFor(jobs: readonly JobView[]): readonly Field[] {
  if (jobs.length !== 1) {
    return ["folder", "queue"];
  }
  return jobs[0]?.state === "complete" ? ["category"] : ["name", "folder", "queue", "category", "checksum"];
}

/** A job that finished leaves the fields it no longer offers unsent and unchecked. */
export function offered(draft: Draft, jobs: readonly JobView[]): Draft {
  const shown = fieldsFor(jobs);
  return Object.fromEntries(Object.entries(draft).filter(([field]) => shown.includes(field as Field)));
}

function userChecksum(job: JobView): string | undefined {
  const given = job.checksums?.find((checksum) => checksum.origin === "user");
  return given === undefined ? undefined : `${given.algorithm}:${given.expected}`;
}

const PICK: Record<Field, (job: JobView) => string | undefined> = {
  name: (job) => job.name,
  folder: (job) => job.directory,
  queue: (job) => job.queue,
  category: (job) => (job.isCategoryChosen ? job.category : AUTOMATIC),
  checksum: userChecksum,
};

const PARAM: Record<Field, keyof JobUpdateParams> = { name: "name", folder: "directory", queue: "queue", category: "category", checksum: "checksum" };

export function isMixed(jobs: readonly JobView[], field: Field): boolean {
  return new Set(jobs.map(PICK[field])).size > 1;
}

export function startValue(jobs: readonly JobView[], field: Field): string {
  const first = jobs[0];
  return first === undefined || isMixed(jobs, field) ? "" : (PICK[field](first) ?? "");
}

function changed(typed: string | undefined, current: string | undefined): string | undefined {
  const next = typed?.trim() ?? "";
  return next === "" || next === current ? undefined : next;
}

function checksumChange(typed: string | undefined, current: string | undefined): string | null | undefined {
  if (typed === undefined) {
    return undefined;
  }
  const next = trimEdge(typed);
  if (next === "") {
    return current === undefined ? undefined : null;
  }
  return next === current ? undefined : next;
}

function categoryChange(typed: string | undefined, current: string | undefined): string | null | undefined {
  if (typed === undefined || typed === current) {
    return undefined;
  }
  return typed === AUTOMATIC ? null : typed;
}

const CHANGE: Record<Field, (typed: string | undefined, current: string | undefined) => string | null | undefined> = {
  name: changed,
  folder: changed,
  queue: changed,
  category: categoryChange,
  checksum: checksumChange,
};

export type RequestChange = Omit<JobUpdateParams, "id">;

export function updates(jobs: readonly JobView[], draft: Draft, request: RequestChange = {}): JobUpdateParams[] {
  const fields = fieldsFor(jobs);
  const calls = jobs.map((job) => {
    const values = fields.map((field) => [field, CHANGE[field](draft[field], PICK[field](job))] as const);
    const params: JobUpdateParams = { id: job.id, ...(jobs.length === 1 ? request : {}) };
    for (const [field, value] of values) {
      if (value !== undefined) {
        Object.assign(params, { [PARAM[field]]: value });
      }
    }
    return params;
  });
  return calls.filter((params) => Object.keys(params).length > 1);
}

export function problems(draft: Draft): Partial<Record<Field, string>> {
  const found: Partial<Record<Field, string>> = {};
  if (draft.name !== undefined && draft.name.trim() === "") {
    found.name = message("edit-name-required");
  }
  const folder = draft.folder?.trim() ?? "";
  if (folder !== "" && !isAbsoluteFolder(folder)) {
    found.folder = message("edit-folder-not-full");
  }
  if (draft.checksum !== undefined && readChecksum(draft.checksum).kind === "malformed") {
    found.checksum = message("checksum-malformed");
  }
  return found;
}

export function touched(draft: Draft): Field[] {
  return (Object.keys(draft) as Field[]).filter((field) => draft[field] !== undefined);
}

/** The touched fields that change the file: a category does not. */
function fileFields(draft: Draft): Field[] {
  return touched(draft).filter((field) => field !== "category");
}

/** A refused check shows under the field it concerns when that is the one field that changed; anything else at the top of the sheet. */
export type Refusal = { field: Field | OptionField | "sheet"; text: Words; header?: FieldRefusal["header"]; signIn?: SignInPart };

/** A refused check in the sheet's words: `clause` is how the alert's "{reason}" says it, and `field` the field it concerns when the data says which. */
type Check = { field?: Field; clause: string };

function checkRefusal(error: unknown): Check | undefined {
  const data = engineData(error);
  if (data?.takenName !== undefined) {
    return { field: "name", clause: message("edit-clause-file-exists", { name: data.takenName }) };
  }
  if (data?.storage === "permission_denied") {
    return { field: "folder", clause: message("edit-clause-permission") };
  }
  return data?.kind === "invalid_input" ? { clause: reasonOf(error) } : undefined;
}

function asSentence(clause: string): string {
  return endSentence(clause.charAt(0).toUpperCase() + clause.slice(1));
}

/** What a refused save says: an option under its field in the window's words, a failure of the credential store or of options alone as such, else as `refusal` words a move. `rows` are the header rows that were sent. */
export function saveRefusal(draft: Draft, error: unknown, rows: readonly HeaderRow[] = []): Refusal {
  if (categoryPlace(error) !== undefined) {
    return { field: "category", text: categoryRefused() };
  }
  const full = fullSentence("edit-data-folder-full", error);
  if (full !== undefined) {
    return { field: "sheet", text: full };
  }
  const place = placeOf(error);
  const shown = place === undefined ? undefined : refusalAt(place, rows)[place.field];
  if (place !== undefined && shown !== undefined) {
    return { field: place.field, ...shown };
  }
  const words = failureWords(error);
  if (words !== undefined || fileFields(draft).length === 0) {
    return { field: "sheet", text: message("edit-save-failed", { reason: endSentence(words ?? reasonOf(error)) }) };
  }
  return refusal(draft, error);
}

export function refusal(draft: Draft, error: unknown): Refusal {
  const folder = folderWords(error);
  if (folder !== undefined) {
    return { field: draft.folder === undefined ? "sheet" : "folder", text: folder };
  }
  const fields = fileFields(draft).filter((field) => field !== "queue");
  const only = fields.length === 1 ? fields[0] : undefined;
  const check = checkRefusal(error);
  const concerns = check?.field ?? only;
  if (check !== undefined && only !== undefined && concerns === only) {
    return { field: only, text: check.field === undefined ? endSentence(check.clause) : asSentence(check.clause) };
  }
  return { field: "sheet", text: message("edit-move-failed", { reason: endSentence(check?.clause ?? reasonOf(error)) }) };
}

export async function save(api: EngineApi, calls: readonly JobUpdateParams[]): Promise<void> {
  for (const params of calls) {
    await api.jobUpdate(params);
  }
}

/** Unknown sizes count as nothing. */
export function remainingBytes(jobs: readonly JobView[]): number {
  return jobs.reduce((sum, job) => sum + Math.max(0, (job.totalBytes ?? 0) - job.completedBytes), 0);
}

export interface Need {
  bytes: number;
  count: number;
}

export function spaceWarning(volume: { volume: string; freeBytes: number } | undefined, need: Need, base: SizeBase): string | undefined {
  if (volume === undefined || volume.freeBytes >= need.bytes) {
    return undefined;
  }
  return need.count === 1 ? message("edit-space-warning-one", { volume: volume.volume, free: formatSize(volume.freeBytes, base), needed: formatSize(need.bytes, base) }) : message("edit-space-warning-many", { volume: volume.volume, free: formatSize(volume.freeBytes, base), needed: formatSize(need.bytes, base) });
}
