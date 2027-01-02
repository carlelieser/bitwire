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

export interface Placement {
  queue: string;
  checksums: ChecksumView[];
  directory: string | undefined;
  isPaused: boolean;
}

export interface AddHost {
  readonly defaultQueue: string;
  categories: CategoryList;
  all(): JobView[];
  remove(ids: readonly string[]): string[];
  create(given: AddEntry, placement: Placement, plan: Planned): JobView;
  /** The job and input a key was first sent for, or undefined for a new key. */
  addKeyOf(key: string): { id: string; input: string } | undefined;
  recordAddKey(key: string, id: string, input: string): void;
}

function checkRows(inputs: readonly AddInput[]): void {
  if (inputs.length > MAX_ROWS) {
    throw refused({ kind: "invalid_params", maxRows: MAX_ROWS }, `inputs has more than ${MAX_ROWS} rows`);
  }
}

export interface ListingBound {
  entries: number;
  bytes: number;
}

const LISTING: ListingBound = { entries: MAX_LISTED, bytes: MAX_LISTED_BYTES };

export function listed(jobs: readonly JobView[], bound: ListingBound = LISTING): JobView[] {
  let bytes = 1;
  const views: JobView[] = [];
  for (const job of jobs.slice(0, bound.entries)) {
    bytes += ENCODER.encode(JSON.stringify(job)).length + 1;
    if (bytes > bound.bytes) {
      break;
    }
    views.push(job);
  }
  return views;
}

interface Outcome {
  added: JobView[];
  skipped: JobView[];
  notApplied: number[];
  notAdded: NotAdded[];
  sameAdd: { index: number; id: string }[];
}

function answer({ added, skipped, notApplied, notAdded, sameAdd }: Outcome): AddResult {
  const skips = { ...(skipped.length === 0 ? {} : { skipped: listed(skipped), skippedIds: skipped.map((job) => job.id) }), skippedCount: skipped.length };
  const notes = { ...(notApplied.length === 0 ? {} : { requestOptionsNotApplied: notApplied }), ...(notAdded.length === 0 ? {} : { notAdded }), ...(sameAdd.length === 0 ? {} : { sameAdd }) };
  return { jobs: listed(added), addedCount: added.length, ids: added.map((job) => job.id), ...skips, ...notes };
}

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

function checkDirectory(host: AddHost, directory: string | undefined): void {
  if (directory !== undefined && !isFullFolder(directory)) {
    throw refused({ kind: "invalid_input", field: "directory", path: "options.directory", rule: { name: "notAbsolute" } }, "directory must be an absolute path");
  }
  const torrent = host.all()[0];
  if (directory?.includes("inside-torrent") === true && torrent !== undefined) {
    throw refused({ kind: "invalid_input", field: "directory", path: "options.directory", jobId: torrent.id }, `directory is inside the folder of job ${torrent.id}`);
  }
}

function checkPaths(entries: readonly AddEntry[], directory: string | undefined): void {
  entries.forEach((entry, index) => {
    const refusal = pathRefusal(directory, entry.name ?? factsAtAdd(entry.input).suggestedName ?? entry.input, index);
    if (refusal !== undefined) {
      throw refusal;
    }
  });
}

function byInput(jobs: readonly JobView[]): Map<string, JobView> {
  return new Map([...jobs].reverse().map((job) => [job.input, job]));
}

/** `job.add`; a job without its own policy takes `conflict`, the setting as it is now, and `skip` leaves out a file's name. */
export function addJobs(host: AddHost, params: JobAddParams, conflict: ConflictPolicy): AddResult {
  const entries = entriesOf(host, params);
  const checksums = new Map(entries.map((entry) => [entry.input, givenChecksums(entry)] as const));
  const outcome: Outcome = { added: [], skipped: [], notApplied: [], notAdded: [], sameAdd: [] };
  const sameByIndex = new Map<number, string>();
  const seenKeys = new Set<string>();
  const liveIds = new Set(host.all().map((job) => job.id));
  for (const [index, entry] of entries.entries()) {
    if (entry.key === undefined) {
      continue;
    }
    if (seenKeys.has(entry.key)) {
      throw refused({ kind: "invalid_input", field: "key", path: `inputs[${index}].key` }, `add key ${entry.key} was sent twice in one call`);
    }
    seenKeys.add(entry.key);
    const held = host.addKeyOf(entry.key);
    if (held === undefined || !liveIds.has(held.id)) {
      continue;
    }
    if (held.input !== entry.input) {
      throw refused({ kind: "invalid_input", field: "key", path: `inputs[${index}].key` }, `add key ${entry.key} was already used for another input`);
    }
    sameByIndex.set(index, held.id);
  }
  const policy = params.onDuplicate ?? "error";
  const queue = params.options?.queue ?? host.defaultQueue;
  const placed = (entry: AddEntry): Placement => ({ queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory, isPaused: params.options?.start === "paused" });
  const plans = planAdd(params.inputs, params.options);
  checkKeychainAdd(entries.map((entry) => entry.input));
  checkDataFolder(entries.map((entry) => entry.input));
  checkDirectory(host, params.options?.directory);
  checkPaths(entries, params.options?.directory);
  const existing = byInput(host.all());
  const create = (entry: AddEntry, plan: Planned): JobView => {
    const job = host.create(entry, placed(entry), plan);
    if (entry.key !== undefined) {
      host.recordAddKey(entry.key, job.id, entry.input);
    }
    return job;
  };
  for (const [index, entry] of entries.entries()) {
    const sameId = sameByIndex.get(index);
    if (sameId !== undefined) {
      outcome.sameAdd.push({ index, id: sameId });
      continue;
    }
    const found = existing.get(entry.input);
    const plan = { conflict, ...plans[index] };
    if (plan.conflict === "skip" && hasFile(host.all(), entry.name, params.options?.directory)) {
      outcome.notAdded.push({ index, reason: "file_exists" });
    } else if (found === undefined || policy === "add") {
      outcome.added.push(create(entry, plan));
    } else if (policy === "skip") {
      outcome.skipped.push(found);
      outcome.notApplied.push(...(plan.request === undefined ? [] : [index]));
    } else if (policy === "replace") {
      host.remove([found.id]);
      outcome.added.push(create(entry, plan));
    } else {
      throw refused({ kind: "duplicate", jobId: found.id }, `job ${found.id} already downloads this`);
    }
  }
  return answer(outcome);
}
