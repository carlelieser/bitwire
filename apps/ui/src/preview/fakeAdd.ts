// The fake engine's `job.add`: one job per input, or the duplicate's
// treatment, as the engine decides, within the engine's bounds: how many
// inputs a call takes, and an answer that lists views of the first jobs only,
// with the count and id of every one (ARCHITECTURE §9.2).

import type { AddEntry, AddInput, AddResult, ChecksumView, ConflictPolicy, JobAddParams, JobView, NotAdded } from "../engine/rpc.gen";
import { type CategoryList, checkAddCategories, withCategory } from "./categories";
import { givenChecksums } from "./fakeChecksums";
import { hasFile } from "./fakeConflicts";
import { checkDataFolder } from "./fakeFull";
import { checkKeychainAdd } from "./fakeKeychain";
import { pathRefusal } from "./fakePaths";
import { type Planned, planAdd, withoutLogin } from "./fakeRequest";
import { factsAtAdd } from "./probes";
import { isFullFolder, refused } from "./refusals";

const MAX_ROWS = 10_000;
const MAX_LISTED = 1_000;
const MAX_LISTED_BYTES = 4 * 1024 * 1024;
const ENCODER = new TextEncoder();

/** Where `job.add` puts a job: its queue, the checksums it came with, and the folder asked for. */
export interface Placement {
  queue: string;
  checksums: ChecksumView[];
  directory: string | undefined;
  /** Stored paused, in the add's own write, as `options.start: "paused"` asks. */
  isPaused: boolean;
}

/** What `job.add` needs of the fake's jobs. */
export interface AddHost {
  readonly defaultQueue: string;
  categories: CategoryList;
  all(): JobView[];
  remove(ids: readonly string[]): string[];
  create(given: AddEntry, placement: Placement, plan: Planned): JobView;
}

/** Refuses a call with more inputs than one takes, before anything is added. */
function checkRows(inputs: readonly AddInput[]): void {
  if (inputs.length > MAX_ROWS) {
    throw refused({ kind: "invalid_params", maxRows: MAX_ROWS }, `inputs has more than ${MAX_ROWS} rows`);
  }
}

/** The first jobs' views, up to the count and the bytes an answer lists. */
/** How many views an answer lists, and in how many bytes of its array. */
export interface ListingBound {
  entries: number;
  bytes: number;
}

const LISTING: ListingBound = { entries: MAX_LISTED, bytes: MAX_LISTED_BYTES };

/** The first views that fit, counted as the engine counts them: the array's brackets and commas too. */
export function listed(jobs: readonly JobView[], bound: ListingBound = LISTING): JobView[] {
  let bytes = 1;
  const views: JobView[] = [];
  for (const job of jobs.slice(0, bound.entries)) {
    // Each view brings its comma, or the closing bracket after the last.
    bytes += ENCODER.encode(JSON.stringify(job)).length + 1;
    if (bytes > bound.bytes) {
      break;
    }
    views.push(job);
  }
  return views;
}

/** What one add did. */
interface Outcome {
  added: JobView[];
  skipped: JobView[];
  notApplied: number[];
  notAdded: NotAdded[];
}

function answer({ added, skipped, notApplied, notAdded }: Outcome): AddResult {
  // As the engine: the count always, the list only when it has a job.
  const skips = { ...(skipped.length === 0 ? {} : { skipped: listed(skipped) }), skippedCount: skipped.length };
  const notes = { ...(notApplied.length === 0 ? {} : { requestOptionsNotApplied: notApplied }), ...(notAdded.length === 0 ? {} : { notAdded }) };
  return { jobs: listed(added), addedCount: added.length, ids: added.map((job) => job.id), ...skips, ...notes };
}

/** The call's entries, refused as the engine refuses them before adding any. */
function entriesOf(host: AddHost, params: JobAddParams): AddEntry[] {
  checkRows(params.inputs);
  checkAddCategories(params.inputs, params.options?.category, host.categories());
  const entries = params.inputs.map((given): AddEntry => withCategory(withoutLogin(typeof given === "string" ? { input: given } : given), params.options?.category));
  const unsupported = entries.find((entry) => entry.input.includes("unsupported"));
  if (unsupported !== undefined) {
    throw refused({ kind: "unsupported_locator" }, `no adapter downloads ${unsupported.input}`);
  }
  return entries;
}

/** Refuses the add whose folder is no full path, in the shape the engine sends: the folder's field, its place, and its rule. */
function checkDirectory(host: AddHost, directory: string | undefined): void {
  if (directory !== undefined && !isFullFolder(directory)) {
    throw refused({ kind: "invalid_input", field: "directory", path: "options.directory", rule: { name: "notAbsolute" } }, "directory must be an absolute path");
  }
  const torrent = host.all()[0];
  if (directory?.includes("inside-torrent") === true && torrent !== undefined) {
    throw refused({ kind: "invalid_input", field: "directory", path: "options.directory", jobId: torrent.id }, `directory is inside the folder of job ${torrent.id}`);
  }
}

/** Refuses the add when a row's folder and name together are too long, as the engine does before adding any. */
function checkPaths(entries: readonly AddEntry[], directory: string | undefined): void {
  entries.forEach((entry, index) => {
    const refusal = pathRefusal(directory, entry.name ?? factsAtAdd(entry.input).suggestedName ?? entry.input, index);
    if (refusal !== undefined) {
      throw refusal;
    }
  });
}

/** The first job of each input, as a duplicate is found. */
function byInput(jobs: readonly JobView[]): Map<string, JobView> {
  return new Map([...jobs].reverse().map((job) => [job.input, job]));
}

/** `job.add`; a job without its own policy takes `conflict`, the setting as it is now, and `skip` leaves out a file's name. */
export function addJobs(host: AddHost, params: JobAddParams, conflict: ConflictPolicy): AddResult {
  const entries = entriesOf(host, params);
  const checksums = new Map(entries.map((entry) => [entry.input, givenChecksums(entry)] as const));
  const outcome: Outcome = { added: [], skipped: [], notApplied: [], notAdded: [] };
  const policy = params.onDuplicate ?? "error";
  const queue = params.options?.queue ?? host.defaultQueue;
  const placed = (entry: AddEntry): Placement => ({ queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory, isPaused: params.options?.start === "paused" });
  const plans = planAdd(params.inputs, params.options);
  checkKeychainAdd(entries.map((entry) => entry.input));
  checkDataFolder(entries.map((entry) => entry.input));
  checkDirectory(host, params.options?.directory);
  checkPaths(entries, params.options?.directory);
  const existing = byInput(host.all());
  for (const [index, entry] of entries.entries()) {
    const found = existing.get(entry.input);
    const plan = { conflict, ...plans[index] };
    if (plan.conflict === "skip" && hasFile(host.all(), entry.name, params.options?.directory)) {
      outcome.notAdded.push({ index, reason: "file_exists" });
    } else if (found === undefined || policy === "add") {
      outcome.added.push(host.create(entry, placed(entry), plan));
    } else if (policy === "skip") {
      outcome.skipped.push(found);
      outcome.notApplied.push(...(plan.request === undefined ? [] : [index]));
    } else if (policy === "replace") {
      host.remove([found.id]);
      outcome.added.push(host.create(entry, placed(entry), plan));
    } else {
      throw refused({ kind: "duplicate", jobId: found.id }, `job ${found.id} already downloads this`);
    }
  }
  return answer(outcome);
}
