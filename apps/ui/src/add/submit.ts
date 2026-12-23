// What adding the dialog's rows does: the calls to `job.add` and what they report
// (FEATURES §5 "Add dialog").

import type { AddInput, AddOptions, AddResult, EngineApi, JobView } from "../engine/rpc.gen";
import { withPluginFields } from "../plugins/addFields";
import type { AddEntryPluginFields, ExtensionValues } from "../plugins/wire";
import { addInput, type DuplicateChoice, type Entry, toAdd } from "./model";

/** The most inputs one `job.add` takes (ARCHITECTURE §9.2). */
export const MAX_ADD_ROWS = 10_000;
/** The most bytes of inputs one call carries: a message holds 16 MiB, and the rest of the call fits in what this leaves. */
export const MAX_ADD_BYTES = 12 * 1024 * 1024;
/** The most ids one `job.list` or `job.pause` is given here, so each answer lists every job it read or changed. */
const MAX_IDS = 1_000;

const ENCODER = new TextEncoder();

export interface Submission {
  entries: readonly Entry[];
  /** Blank uses the folder resolution decides. */
  folder: string;
  /** Queue id; absent leaves the engine's default queue to decide. */
  queue?: string;
  isPaused: boolean;
  /** What each row carries for plugins (PLUGINS §7.5 "The add dialog"). */
  pluginFields?: (entry: Entry) => AddEntryPluginFields;
  /** What each call's options carry for plugins: its batch's shared step options. */
  callFields?: (onDuplicate: DuplicateChoice) => { stepOptions?: ExtensionValues };
}

/** What an add did: the jobs it made, the rows whose options no job took, and the rows it left out. */
export interface Added {
  jobs: JobView[];
  /** Rows left out as duplicates that carried options: the job they match keeps its own. */
  notApplied: Entry[];
  /** Rows the engine added no job for, each with the reason it gave. */
  notAdded: NotAddedRow[];
}

/**
 * The call the engine refused, which added nothing, and the calls before it,
 * which did: `failed` are the refused call's rows, `sent` the rows of the calls
 * that were added, which must not be sent again.
 */
export class AddFailure extends Error {
  readonly failed: readonly Entry[];
  readonly sent: readonly Entry[];

  constructor(cause: unknown, failed: readonly Entry[], sent: readonly Entry[] = []) {
    super("job.add failed", { cause });
    this.name = "AddFailure";
    this.failed = failed;
    this.sent = sent;
  }
}

/** A row the engine left out; `reason` is as the engine sent it, which a newer engine may extend. */
export interface NotAddedRow {
  entry: Entry;
  reason: string;
}

/** The ways of treating a duplicate; each is one call or more, since `onDuplicate` is the call's. */
const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

function callOptions(submission: Submission): AddOptions {
  const folder = submission.folder.trim();
  return { ...(folder === "" ? {} : { directory: folder }), ...(submission.queue === undefined ? {} : { queue: submission.queue }) };
}

/** One call's rows and inputs. */
interface Chunk {
  rows: Entry[];
  inputs: AddInput[];
}

/** The rows in calls of at most `MAX_ADD_ROWS` inputs and `MAX_ADD_BYTES` of them, in order. */
export function chunked(rows: readonly Entry[], inputOf: (entry: Entry) => AddInput): Chunk[] {
  const chunks: Chunk[] = [];
  let bytes = 0;
  for (const row of rows) {
    const input = inputOf(row);
    const size = ENCODER.encode(JSON.stringify(input)).length + 1;
    const last = chunks.at(-1);
    const isFull = last === undefined || last.rows.length >= MAX_ADD_ROWS || bytes + size > MAX_ADD_BYTES;
    if (isFull) {
      chunks.push({ rows: [row], inputs: [input] });
      bytes = size;
    } else {
      last.rows.push(row);
      last.inputs.push(input);
      bytes += size;
    }
  }
  return chunks;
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

/** The views of `ids`, in order: those listed, and the rest read again a page at a time. */
async function viewsOf(api: EngineApi, ids: readonly string[], listed: Map<string, JobView>): Promise<JobView[]> {
  const missing = ids.filter((id) => !listed.has(id));
  for (let start = 0; start < missing.length; start += MAX_IDS) {
    const page = await api.jobList({ ids: missing.slice(start, start + MAX_IDS), limit: MAX_IDS });
    page.jobs.forEach((job) => listed.set(job.id, job));
  }
  return ids.flatMap((id) => listed.get(id) ?? []);
}

/** Pauses the jobs a page at a time; the views the engine answers are the paused ones. */
async function paused(api: EngineApi, ids: readonly string[]): Promise<Map<string, JobView>> {
  const views = new Map<string, JobView>();
  for (let start = 0; start < ids.length; start += MAX_IDS) {
    const changed = await api.jobPause({ ids: ids.slice(start, start + MAX_IDS) });
    changed.jobs.forEach((job) => views.set(job.id, job));
  }
  return views;
}

/** Pauses the jobs `tally` holds from `from` on, keeping the paused views; a failure throws an `AddFailure`, as the jobs were added. */
async function pauseFrom(api: EngineApi, tally: Tally, from: number): Promise<void> {
  try {
    (await paused(api, tally.ids.slice(from))).forEach((job, id) => tally.views.set(id, job));
  } catch (error: unknown) {
    throw new AddFailure(error, [], tally.sent);
  }
}

/**
 * Sends every call of one duplicate treatment, adding what each answers to
 * `tally`, and pauses each call's jobs before the next when asked, so a
 * refused later call leaves none of them running; a refused call throws an
 * `AddFailure`.
 */
async function sendTreatment(api: EngineApi, submission: Submission, onDuplicate: DuplicateChoice, tally: Tally): Promise<void> {
  const rows = toAdd(submission.entries).filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
  const inputOf = (entry: Entry) => withPluginFields(addInput(entry), submission.pluginFields?.(entry) ?? {});
  const options: AddOptions = { ...callOptions(submission), ...submission.callFields?.(onDuplicate) };
  for (const chunk of chunked(rows, inputOf)) {
    const from = tally.ids.length;
    try {
      tally.take(chunk.rows, await api.jobAdd({ inputs: chunk.inputs, options, onDuplicate }));
    } catch (error: unknown) {
      throw new AddFailure(error, chunk.rows, tally.sent);
    }
    if (submission.isPaused) {
      await pauseFrom(api, tally, from);
    }
  }
}

/**
 * Adds the jobs: the rows in as few calls as the engine takes, each row with
 * its own options; each call is added whole or not at all. Rows that treat a
 * duplicate differently cannot share a call, since `onDuplicate` belongs to
 * the call, and rows past what one call takes go in the next; each call is a
 * batch of its own, so its batch steps' options go with it. Pauses each
 * call's jobs when asked. An input that became a job since the dialog looked is left
 * out, like any other duplicate nobody chose to repeat. A refused call throws
 * an `AddFailure` naming its rows and the rows already added.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<Added> {
  const tally = new Tally();
  for (const onDuplicate of DUPLICATE_ORDER) {
    await sendTreatment(api, submission, onDuplicate, tally);
  }
  try {
    return { jobs: await viewsOf(api, tally.ids, tally.views), notApplied: tally.notApplied, notAdded: tally.notAdded };
  } catch (error: unknown) {
    throw new AddFailure(error, [], tally.sent);
  }
}
