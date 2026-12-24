// What adding the dialog's rows does: the calls to `job.add` and what they report
// (FEATURES §5 "Add dialog").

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

/** What an add did: every job it made, the views it could read, the rows whose options no job took, and the rows it left out. */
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

/** The jobs an add made, for the window to show: every id, and the views read back. */
export type AddedJobs = Pick<Added, "ids" | "jobs">;

/** A row the engine left out; `reason` is as the engine sent it, which a newer engine may extend. */
export interface NotAddedRow {
  entry: Entry;
  reason: string;
}

/** The ways of treating a duplicate; each is one call or more, since `onDuplicate` is the call's. */
export const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

function callOptions(submission: Submission): AddOptions {
  const folder = submission.folder.trim();
  return {
    ...(folder === "" ? {} : { directory: folder }),
    ...(submission.queue === undefined ? {} : { queue: submission.queue }),
    ...(submission.isPaused ? { start: "paused" as const } : {}),
  };
}

/** What the calls so far added: each job's id in order, the views they listed, and their notes on rows. */
class Tally {
  readonly ids: string[] = [];
  readonly views = new Map<string, JobView>();
  readonly sent: Entry[] = [];
  readonly notApplied: Entry[] = [];
  readonly notAdded: NotAddedRow[] = [];

  take(rows: readonly Entry[], result: AddResult): void {
    this.ids.push(...(result.ids ?? result.jobs.map((job) => job.id)));
    result.jobs.forEach((job) => this.views.set(job.id, job));
    this.sent.push(...rows);
    this.notApplied.push(...(result.requestOptionsNotApplied ?? []).flatMap((index) => rows[index] ?? []));
    this.notAdded.push(...(result.notAdded ?? []).flatMap(({ index, reason }) => (rows[index] === undefined ? [] : [{ entry: rows[index], reason }])));
  }
}

/** One way of treating a duplicate: its calls, in order, and the options each carries. */
export interface Treatment {
  onDuplicate: DuplicateChoice;
  chunks: Chunk[];
  options: AddOptions;
}

/** Each way of treating a duplicate that has rows, with its rows in calls the engine takes. */
export function treatments(submission: Submission): Treatment[] {
  const limits = submission.limits ?? DEFAULT_LIMITS;
  const inputOf = (entry: Entry): AddInput => withPluginFields(addInput(entry), submission.pluginFields?.(entry) ?? {});
  const rows = toAdd(submission.entries);
  return DUPLICATE_ORDER.flatMap((onDuplicate) => {
    const own = rows.filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
    const options: AddOptions = { ...callOptions(submission), ...submission.callFields?.(onDuplicate) };
    return own.length === 0 ? [] : [{ onDuplicate, chunks: chunked(own, inputOf, limits), options }];
  });
}

/** Sends every call of one treatment, adding what each answers to `tally`; a refused call throws an `AddFailure`. */
async function sendTreatment(api: EngineApi, treatment: Treatment, tally: Tally): Promise<void> {
  const { onDuplicate, options } = treatment;
  for (const chunk of treatment.chunks) {
    try {
      tally.take(chunk.rows, await api.jobAdd({ inputs: chunk.inputs, options, onDuplicate }));
    } catch (error: unknown) {
      throw new AddFailure(error, chunk.rows, tally.sent, tally.ids);
    }
  }
}

/** The views of `ids`, in order: those listed, and the rest read by id, following each read's cursor, as a page may end before its ids for its bytes (ARCHITECTURE §9.2). */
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
