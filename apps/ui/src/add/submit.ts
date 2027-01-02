import { isOutcomeUnknown } from "../engine/errors";
import type { AddInput, AddOptions, AddResult, EngineApi, JobView } from "../engine/rpc.gen";
import { withPluginFields } from "../plugins/addFields";
import type { AddEntryPluginFields, ExtensionValues } from "../plugins/wire";
import { type Chunk, chunked, DEFAULT_LIMITS, type Limits } from "./chunks";
import { addInput, type DuplicateChoice, type Entry, toAdd } from "./model";

export { chunked, DEFAULT_LIMITS, type Limits, MAX_ADD_BYTES, MAX_ADD_ROWS } from "./chunks";

export interface Submission {
  entries: readonly Entry[];
  /** Blank uses the folder resolution decides. */
  folder: string;
  /** Queue id; absent leaves the engine's default queue to decide. */
  queue?: string;
  /** Adds every job paused, in the call that adds it (`options.start`). */
  isPaused: boolean;
  /** What each row carries for plugins (PLUGINS §7.5 "The add dialog"). */
  pluginFields?: (entry: Entry) => AddEntryPluginFields;
  /** What each call's options carry for plugins: its batch's shared step options. */
  callFields?: (onDuplicate: DuplicateChoice) => { stepOptions?: ExtensionValues };
  /** How much one call and one read carry; the engine's own unless a test sets smaller. */
  limits?: Limits;
}

export interface Added {
  /** Every job the add made, in the order of its rows. */
  ids: string[];
  /** The views of `ids` that the add could read, in the same order: all of them unless reading them failed after the jobs were added. */
  jobs: JobView[];
  /** Rows left out as duplicates that carried options: the job they match keeps its own. */
  notApplied: Entry[];
  /** Rows the engine added no job for, each with the reason it gave. */
  notAdded: NotAddedRow[];
}

/**
 * The call the engine refused, which added nothing, and the calls before it,
 * which did: `failed` are the refused call's rows, `sent` the rows of the calls
 * that were added, which must not be sent again, and `ids` the jobs they made.
 */
export class AddFailure extends Error {
  readonly failed: readonly Entry[];
  readonly sent: readonly Entry[];
  readonly ids: readonly string[];

  constructor(cause: unknown, failed: readonly Entry[], sent: readonly Entry[] = [], ids: readonly string[] = []) {
    super("job.add failed", { cause });
    this.name = "AddFailure";
    this.failed = failed;
    this.sent = sent;
    this.ids = ids;
  }
}

export type AddedJobs = Pick<Added, "ids" | "jobs">;

/** `reason` is as the engine sent it, which a newer engine may extend. */
export interface NotAddedRow {
  entry: Entry;
  reason: string;
}

/** Each is one call or more, since `onDuplicate` is the call's. */
export const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

function callOptions(submission: Submission): AddOptions {
  const folder = submission.folder.trim();
  return {
    ...(folder === "" ? {} : { directory: folder }),
    ...(submission.queue === undefined ? {} : { queue: submission.queue }),
    ...(submission.isPaused ? { start: "paused" as const } : {}),
  };
}

class Tally {
  readonly ids: string[] = [];
  readonly views = new Map<string, JobView>();
  readonly sent: Entry[] = [];
  readonly notApplied: Entry[] = [];
  readonly notAdded: NotAddedRow[] = [];

  take(rows: readonly Entry[], result: AddResult): void {
    result.jobs.forEach((job) => this.views.set(job.id, job));
    // `ids` lists only rows that added a job on this call; a row answered as
    // the same add was added by an earlier send of this chunk, so its id
    // comes from `sameAdd` and lands in the same row order.
    const same = new Map((result.sameAdd ?? []).map((entry) => [entry.index, entry.id]));
    const fresh = [...(result.ids ?? result.jobs.map((job) => job.id))];
    for (let index = 0; index < rows.length; index += 1) {
      const id = same.get(index) ?? (same.has(index) ? undefined : fresh.shift());
      if (id !== undefined) {
        this.ids.push(id);
      }
    }
    this.sent.push(...rows);
    this.notApplied.push(...(result.requestOptionsNotApplied ?? []).flatMap((index) => rows[index] ?? []));
    this.notAdded.push(...(result.notAdded ?? []).flatMap(({ index, reason }) => (rows[index] === undefined ? [] : [{ entry: rows[index], reason }])));
  }
}

export interface Treatment {
  onDuplicate: DuplicateChoice;
  chunks: Chunk[];
  options: AddOptions;
}

function newKey(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function treatments(submission: Submission): Treatment[] {
  const limits = submission.limits ?? DEFAULT_LIMITS;
  const inputOf = (entry: Entry): AddInput => {
    const input = withPluginFields(addInput(entry), submission.pluginFields?.(entry) ?? {});
    const key = newKey();
    return typeof input === "string" ? { input, key } : { ...input, key };
  };
  const rows = toAdd(submission.entries);
  return DUPLICATE_ORDER.flatMap((onDuplicate) => {
    const own = rows.filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
    const options: AddOptions = { ...callOptions(submission), ...submission.callFields?.(onDuplicate) };
    return own.length === 0 ? [] : [{ onDuplicate, chunks: chunked(own, inputOf, limits), options }];
  });
}

async function sendTreatment(api: EngineApi, treatment: Treatment, tally: Tally): Promise<void> {
  const { onDuplicate, options } = treatment;
  for (const chunk of treatment.chunks) {
    try {
      // A reply lost after the engine took the call is resent once with the
      // same keys, so a row the engine already added answers as the same
      // add instead of adding again.
      const result = await api.jobAdd({ inputs: chunk.inputs, options, onDuplicate });
      tally.take(chunk.rows, result);
    } catch (error: unknown) {
      if (!isOutcomeUnknown(error)) {
        throw new AddFailure(error, chunk.rows, tally.sent, tally.ids);
      }
      try {
        tally.take(chunk.rows, await api.jobAdd({ inputs: chunk.inputs, options, onDuplicate }));
      } catch (retryError: unknown) {
        throw new AddFailure(retryError, chunk.rows, tally.sent, tally.ids);
      }
    }
  }
}

/** The rest are read by id, following each read's cursor, as a page may end before its ids for its bytes (ARCHITECTURE §9.2). */
async function viewsOf(api: EngineApi, tally: Tally, maxIds: number): Promise<JobView[]> {
  const missing = tally.ids.filter((id) => !tally.views.has(id));
  for (let start = 0; start < missing.length; start += maxIds) {
    const ids = missing.slice(start, start + maxIds);
    let cursor: string | undefined;
    do {
      const page = await api.jobList({ ids, limit: ids.length, ...(cursor === undefined ? {} : { cursor }) });
      page.jobs.forEach((job) => tally.views.set(job.id, job));
      cursor = page.nextCursor;
    } while (cursor !== undefined);
  }
  return tally.ids.flatMap((id) => tally.views.get(id) ?? []);
}

/**
 * Adds the jobs: the rows in as few calls as the engine takes, each row with
 * its own options; each call is added whole or not at all. Rows that treat a
 * duplicate differently cannot share a call, since `onDuplicate` belongs to
 * the call, and rows past what one call takes go in the next; each call is a
 * batch of its own, so its batch steps' options go with it. **Add paused**
 * adds each call's jobs paused in that call. A refused call throws an
 * `AddFailure` naming its rows and the rows already added. Once every call is
 * added the add has succeeded: a failure to read the views back leaves
 * `jobs` short of `ids`, and nothing is thrown.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<Added> {
  const tally = new Tally();
  for (const treatment of treatments(submission)) {
    await sendTreatment(api, treatment, tally);
  }
  const maxIds = (submission.limits ?? DEFAULT_LIMITS).maxIds;
  const jobs = await viewsOf(api, tally, maxIds).catch(() => tally.ids.flatMap((id) => tally.views.get(id) ?? []));
  return { ids: tally.ids, jobs, notApplied: tally.notApplied, notAdded: tally.notAdded };
}
