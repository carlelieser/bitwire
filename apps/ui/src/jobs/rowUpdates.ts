// What an event makes of a job's row: the job it carries, with the live
// values that still hold kept from the row before.

import type { JobProgress, JobView } from "../engine/rpc.gen";
import { viewState } from "./format";
import type { Row } from "./tableOrder";

/** The row field for the bytes hashed, absent when unknown. */
function verified(bytes: number | undefined): Pick<Row, "verifiedBytes"> {
  return bytes === undefined ? {} : { verifiedBytes: bytes };
}

/** A row's revision after an event for its job; a job with no row before starts at 0. */
function nextRevision(existing: Row | undefined): number {
  return existing === undefined ? 0 : existing.revision + 1;
}

/** A fresh row for a job read from the engine. */
export function readRow(job: JobView, existing: Row | undefined): Row {
  return { job, speed: existing?.speed ?? 0, connections: existing?.connections ?? 0, revision: nextRevision(existing) };
}

/** After `job.added` or `job.updated`. Bytes hashed belong to one verification: one that ended leaves none for the next. */
export function putRow(job: JobView, existing: Row | undefined): Row {
  const isStillVerifying = job.state === "verifying" && existing?.job.state === "verifying";
  return { ...readRow(job, existing), ...verified(isStillVerifying ? existing.verifiedBytes : undefined) };
}

/** After `job.state`: a job that stopped downloading has no speed or connections. */
export function stateRow(job: JobView, existing: Row | undefined): Row {
  const isDownloading = viewState(job.state) === "downloading";
  return {
    job,
    speed: isDownloading ? (existing?.speed ?? 0) : 0,
    connections: isDownloading ? (existing?.connections ?? 0) : 0,
    revision: nextRevision(existing),
  };
}

/** After `job.progress`; what is saved does not change, so the revision stays. */
export function progressRow(row: Row, update: JobProgress): Row {
  const job = { ...row.job, completedBytes: update.completedBytes, totalBytes: update.totalBytes ?? row.job.totalBytes };
  return { job, speed: update.bytesPerSecond, connections: update.connections, revision: row.revision, ...verified(update.verifiedBytes) };
}
