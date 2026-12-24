// What adding the dialog's rows does: the calls to `job.add` and what they report
// (FEATURES §5 "Add dialog").

import type { AddOptions, EngineApi, JobView } from "../engine/rpc.gen";
import { withPluginFields } from "../plugins/addFields";
import type { AddEntryPluginFields, ExtensionValues } from "../plugins/wire";
import { addInput, type DuplicateChoice, type Entry, toAdd } from "./model";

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

/** The rows of the call the engine refused, which added nothing. */
export class AddFailure extends Error {
  readonly failed: readonly Entry[];

  constructor(cause: unknown, failed: readonly Entry[]) {
    super("job.add failed", { cause });
    this.name = "AddFailure";
    this.failed = failed;
  }
}

/** What an add did: the jobs it made, the rows whose options no job took, and the rows it left out. */
export interface Added {
  /** The views the engine listed of the jobs it made: the first of them, not every one past the listing bound. */
  jobs: JobView[];
  /** How many jobs the add made. */
  addedCount: number;
  /** Rows left out as duplicates that carried options: the job they match keeps its own. */
  notApplied: Entry[];
  /** Rows the engine added no job for, each with the reason it gave. */
  notAdded: NotAddedRow[];
}

/** A row the engine left out; `reason` is as the engine sent it, which a newer engine may extend. */
export interface NotAddedRow {
  entry: Entry;
  reason: string;
}

/** The ways of treating a duplicate; each is one call, since `onDuplicate` is the call's. */
const DUPLICATE_ORDER: readonly DuplicateChoice[] = ["skip", "replace", "add"];

function callOptions(submission: Submission): AddOptions {
  const folder = submission.folder.trim();
  return { ...(folder === "" ? {} : { directory: folder }), ...(submission.queue === undefined ? {} : { queue: submission.queue }) };
}

/**
 * Adds the jobs: every row in one call, each with its own options, so they
 * are added together or not at all. Rows that treat a duplicate differently
 * cannot share a call, since `onDuplicate` belongs to the call; each call is
 * a batch of its own, so its batch steps' options go with it. Pauses every
 * job it added when asked, by the ids the engine gives of them all. An input
 * that became a job since the dialog looked is left out, like any other
 * duplicate nobody chose to repeat. A refused
 * call throws an `AddFailure` naming its rows.
 */
export async function submit(api: EngineApi, submission: Submission): Promise<Added> {
  const jobs: JobView[] = [];
  const ids: string[] = [];
  let addedCount = 0;
  const notApplied: Entry[] = [];
  const notAdded: NotAddedRow[] = [];
  for (const onDuplicate of DUPLICATE_ORDER) {
    const rows = toAdd(submission.entries).filter((entry) => (entry.duplicate?.choice ?? "skip") === onDuplicate);
    if (rows.length === 0) {
      continue;
    }
    try {
      const inputs = rows.map((entry) => withPluginFields(addInput(entry), submission.pluginFields?.(entry) ?? {}));
      const options: AddOptions = { ...callOptions(submission), ...submission.callFields?.(onDuplicate) };
      const result = await api.jobAdd({ inputs, options, onDuplicate });
      jobs.push(...result.jobs);
      ids.push(...(result.ids ?? result.jobs.map((job) => job.id)));
      addedCount += result.addedCount ?? result.jobs.length;
      notApplied.push(...(result.requestOptionsNotApplied ?? []).flatMap((index) => rows[index] ?? []));
      notAdded.push(...(result.notAdded ?? []).flatMap(({ index, reason }) => (rows[index] === undefined ? [] : [{ entry: rows[index], reason }])));
    } catch (error: unknown) {
      throw new AddFailure(error, rows);
    }
  }
  if (!submission.isPaused || ids.length === 0) {
    return { jobs, addedCount, notApplied, notAdded };
  }
  const paused = await api.jobPause({ ids });
  // A job the pause skipped, and every job past those a result lists, is as the add left it; events bring the rest.
  const pausedById = new Map(paused.jobs.map((job) => [job.id, job]));
  return { jobs: jobs.map((job) => pausedById.get(job.id) ?? job), addedCount, notApplied, notAdded };
}
