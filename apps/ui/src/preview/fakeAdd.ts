// The fake engine's `job.add`: one job per input, or the duplicate's
// treatment, as the engine decides (ARCHITECTURE §9.2).

import type { AddEntry, AddResult, ChecksumView, ConflictPolicy, JobAddParams, JobView, NotAdded } from "../engine/rpc.gen";
import { type CategoryList, checkAddCategories, withCategory } from "./categories";
import { givenChecksums } from "./fakeChecksums";
import { hasFile } from "./fakeConflicts";
import { checkKeychainAdd } from "./fakeKeychain";
import { pathRefusal } from "./fakePaths";
import { type Planned, planAdd, withoutLogin } from "./fakeRequest";
import { factsAtAdd } from "./probes";
import { refused } from "./refusals";

/** Where `job.add` puts a job: its queue, the checksums it came with, and the folder asked for. */
export interface Placement {
  queue: string;
  checksums: ChecksumView[];
  directory: string | undefined;
}

/** What `job.add` needs of the fake's jobs. */
export interface AddHost {
  readonly defaultQueue: string;
  categories: CategoryList;
  all(): JobView[];
  remove(ids: readonly string[]): string[];
  create(given: AddEntry, placement: Placement, plan: Planned): JobView;
}

/** `job.add`; a job without its own policy takes `conflict`, the setting as it is now, and `skip` leaves out a file's name. */
export function addJobs(host: AddHost, params: JobAddParams, conflict: ConflictPolicy): AddResult {
  checkAddCategories(params.inputs, params.options?.category, host.categories());
  const entries = params.inputs.map((given): AddEntry => withCategory(withoutLogin(typeof given === "string" ? { input: given } : given), params.options?.category));
  const checksums = new Map(entries.map((entry) => [entry.input, givenChecksums(entry)] as const));
  const added: JobView[] = [];
  const skipped: JobView[] = [];
  const policy = params.onDuplicate ?? "error";
  const queue = params.options?.queue ?? host.defaultQueue;
  const unsupported = entries.find((entry) => entry.input.includes("unsupported"));
  if (unsupported !== undefined) {
    throw refused({ kind: "unsupported_locator" }, `no adapter downloads ${unsupported.input}`);
  }
  const plans = planAdd(params.inputs, params.options);
  const notApplied: number[] = [];
  const notAdded: NotAdded[] = [];
  checkKeychainAdd(entries.map((entry) => entry.input));
  entries.forEach((entry, index) => {
    const refusal = pathRefusal(params.options?.directory, entry.name ?? factsAtAdd(entry.input).suggestedName ?? entry.input, index);
    if (refusal !== undefined) {
      throw refusal;
    }
  });
  for (const [index, entry] of entries.entries()) {
    const existing = host.all().find((job) => job.input === entry.input);
    const plan = { conflict, ...plans[index] };
    if (plan.conflict === "skip" && hasFile(host.all(), entry.name, params.options?.directory)) {
      notAdded.push({ index, reason: "file_exists" });
    } else if (existing === undefined || policy === "add") {
      added.push(host.create(entry, { queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory }, plan));
    } else if (policy === "skip") {
      skipped.push(existing);
      notApplied.push(...(plan.request === undefined ? [] : [index]));
    } else if (policy === "replace") {
      host.remove([existing.id]);
      added.push(host.create(entry, { queue, checksums: checksums.get(entry.input) ?? [], directory: params.options?.directory }, plan));
    } else {
      throw refused({ kind: "duplicate", jobId: existing.id }, `job ${existing.id} already downloads this`);
    }
  }
  return { jobs: added, ...(skipped.length === 0 ? {} : { skipped }), ...(notApplied.length === 0 ? {} : { requestOptionsNotApplied: notApplied }), ...(notAdded.length === 0 ? {} : { notAdded }) };
}
