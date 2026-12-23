// The fake engine's new download: the job `job.add` makes of one entry, from
// what the probe says of its address and the options asked for.

import type { AddEntry, ChecksumView, JobView } from "../engine/rpc.gen";
import { type CategoryList, categoryFields } from "./categories";
import type { Planned } from "./fakeRequest";
import { factsAtAdd } from "./probes";

/** Where `job.add` puts a job: its queue, the checksums it came with, and the folder asked for. */
export interface Placement {
  queue: string;
  checksums: ChecksumView[];
  directory: string | undefined;
}

/** What the engine's settings say of a new job: the categories, and each queue's and category's folder. */
export interface NewJobSettings {
  categories: ReturnType<CategoryList>;
  folderFor: (queue: string, category: string) => string | undefined;
}

/** The job one entry becomes, with the id and queue position it is given, queued. */
export function newJob(asked: { given: AddEntry; placement: Placement; plan: Planned }, at: { id: string; position: number }, settings: NewJobSettings): JobView {
  const { given, placement, plan } = asked;
  const { input } = given;
  const { queue, checksums } = placement;
  const probe = factsAtAdd(input);
  const name = given.name ?? probe.suggestedName ?? input;
  const known = { ...(probe.size === undefined ? {} : { totalBytes: probe.size }), ...(probe.mime === undefined ? {} : { mime: probe.mime }), ...(checksums.length === 0 ? {} : { checksums }) };
  const limits = {
    ...(plan.maxConnections === undefined ? {} : { maxConnections: plan.maxConnections }),
    ...(plan.downloadLimit === undefined ? {} : { downloadLimit: plan.downloadLimit }),
  };
  const sorted = categoryFields(given.category, { name, mime: probe.mime }, settings.categories);
  const directory = placement.directory ?? settings.folderFor(queue, sorted.category);
  const conflict = plan.conflict ?? "rename";
  return { id: at.id, queue, name, input, state: "queued", completedBytes: 0, createdAt: Math.floor(Date.now() / 1000), position: at.position, conflict, ...known, ...limits, ...sorted, ...(directory === undefined ? {} : { directory }) };
}
