// What the edit sheet changes and how a save is sent (FEATURES §5 "Job editor").

import { isAbsoluteFolder, reason } from "../add/model";
import { MALFORMED_TEXT, readChecksum, trimEdge } from "../checksum/text";
import type { EngineApi, JobUpdateParams, JobView } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "../jobs/format";

export type Field = "name" | "folder" | "queue" | "checksum";

/** What the person changed; a field not in it is untouched and not applied. */
export type Draft = Partial<Record<Field, string>>;

/** One job has all the fields; several have only those that make sense for every job. */
export function fieldsFor(count: number): readonly Field[] {
  return count === 1 ? ["name", "folder", "queue", "checksum"] : ["folder", "queue"];
}

/** The checksum the user gave, written as the field takes it. */
function userChecksum(job: JobView): string | undefined {
  const given = job.checksums?.find((checksum) => checksum.origin === "user");
  return given === undefined ? undefined : `${given.algorithm}:${given.expected}`;
}

const PICK: Record<Field, (job: JobView) => string | undefined> = {
  name: (job) => job.name,
  folder: (job) => job.directory,
  queue: (job) => job.queue,
  checksum: userChecksum,
};

/** The `job.update` parameter each field is sent as. */
const PARAM: Record<Field, keyof JobUpdateParams> = { name: "name", folder: "directory", queue: "queue", checksum: "checksum" };

/** The jobs' values for a field, which are not all the same when the sheet shows "Mixed". */
export function isMixed(jobs: readonly JobView[], field: Field): boolean {
  return new Set(jobs.map(PICK[field])).size > 1;
}

/** What a field starts with: the shared value, or nothing when the jobs differ. */
export function startValue(jobs: readonly JobView[], field: Field): string {
  const first = jobs[0];
  return first === undefined || isMixed(jobs, field) ? "" : (PICK[field](first) ?? "");
}

/** The trimmed new value; nothing when the field is untouched, empty, or what the job has. */
function changed(typed: string | undefined, current: string | undefined): string | undefined {
  const next = typed?.trim() ?? "";
  return next === "" || next === current ? undefined : next;
}

/** What to send for a checksum: the new text, `null` to remove the one given, nothing when unchanged. */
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

function changeOf(field: Field, typed: string | undefined, current: string | undefined): string | null | undefined {
  return field === "checksum" ? checksumChange(typed, current) : changed(typed, current);
}

/** The call for each job the draft changes; jobs it leaves alone are skipped. */
export function updates(jobs: readonly JobView[], draft: Draft): JobUpdateParams[] {
  const fields = fieldsFor(jobs.length);
  const calls = jobs.map((job) => {
    const values = fields.map((field) => [field, changeOf(field, draft[field], PICK[field](job))] as const);
    const params: JobUpdateParams = { id: job.id };
    for (const [field, value] of values) {
      if (value !== undefined) {
        Object.assign(params, { [PARAM[field]]: value });
      }
    }
    return params;
  });
  return calls.filter((params) => Object.keys(params).length > 1);
}

/** Why the draft cannot be saved yet, per field. */
export function problems(draft: Draft): Partial<Record<Field, string>> {
  const found: Partial<Record<Field, string>> = {};
  if (draft.name !== undefined && draft.name.trim() === "") {
    found.name = "Enter a name.";
  }
  const folder = draft.folder?.trim() ?? "";
  if (folder !== "" && !isAbsoluteFolder(folder)) {
    found.folder = "Enter a full folder path.";
  }
  if (draft.checksum !== undefined && readChecksum(draft.checksum).kind === "malformed") {
    found.checksum = MALFORMED_TEXT;
  }
  return found;
}

/** The fields the draft touches, which tell where the engine's refusal belongs. */
export function touched(draft: Draft): Field[] {
  return (Object.keys(draft) as Field[]).filter((field) => draft[field] !== undefined);
}

/** A refusal shows under the one field that changed, else at the top of the sheet. */
export type Refusal = { field: Field | "sheet"; text: string };

export function refusal(draft: Draft, error: unknown): Refusal {
  const fields = touched(draft).filter((field) => field !== "queue");
  const found = reason(error);
  const text = found.endsWith(".") ? found : `${found}.`;
  if (fields.length === 1 && fields[0] !== undefined) {
    return { field: fields[0], text };
  }
  return { field: "sheet", text: `Couldn't move the file: ${text}` };
}

/** Saves each job in turn and stops at the first the engine refuses. */
export async function save(api: EngineApi, calls: readonly JobUpdateParams[]): Promise<void> {
  for (const params of calls) {
    await api.jobUpdate(params);
  }
}

/** Bytes the jobs still have to fetch; unknown sizes count as nothing. */
export function remainingBytes(jobs: readonly JobView[]): number {
  return jobs.reduce((sum, job) => sum + Math.max(0, (job.totalBytes ?? 0) - job.completedBytes), 0);
}

/** What the jobs still have to fetch, and how many jobs that is. */
export interface Need {
  bytes: number;
  count: number;
}

/** Set when the new folder's volume has less room than the jobs still need. */
export function spaceWarning(volume: { volume: string; freeBytes: number } | undefined, need: Need, base: SizeBase): string | undefined {
  if (volume === undefined || volume.freeBytes >= need.bytes) {
    return undefined;
  }
  const what = need.count === 1 ? "this download needs" : "these downloads need";
  return `${volume.volume} has ${formatSize(volume.freeBytes, base)} free; ${what} ${formatSize(need.bytes, base)}.`;
}
