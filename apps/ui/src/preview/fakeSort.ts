// The fake engine's `job.list` orders and cursors, by the engine's rules
// (FEATURES §5 "Sorting and order", ARCHITECTURE §9.2): a key, then the
// id, both in the sort's direction; an unknown size below every known
// one; names folded as search words are and compared by code point;
// states by their place in a job's life; checksums by what they found;
// places in the one order every job holds, lowest first; without a sort, by id; a cursor of another order refused, and one that
// names no job paging from where it would sort.

import type { JobState, JobView, ListSort, SortField } from "../engine/rpc.gen";
import { compareIds, isJobId } from "./jobIds";
import { refused } from "./refusals";
import { folded } from "./searchWords";

type Key = string | number | null;

/** Where each state comes in a job's life, as `JobState::rank`. */
export const STATE_RANK: Readonly<Record<JobState, number>> = {
  queued: 0,
  starting: 1,
  resolving: 2,
  active: 3,
  waiting: 4,
  paused: 5,
  verifying: 6,
  post_processing: 7,
  failed: 8,
  complete: 9,
};

/** As `checksum_rank`: a mismatch 0, unverified 1, verified 2, none 3; an ignored piece checksum does not count. */
function checksumRank(entry: JobView): number {
  const counted = (entry.checksums ?? []).filter((checksum) => checksum.status !== "ignored");
  if (counted.length === 0) {
    return 3;
  }
  if (counted.some((checksum) => checksum.status === "mismatch")) {
    return 0;
  }
  return counted.every((checksum) => checksum.status === "verified") ? 2 : 1;
}

/** The engine always sends a position; only the generated type marks it optional. */
export function positionOf(entry: JobView): number {
  return entry.position ?? 0;
}

function keyOf(entry: JobView, by: SortField): Key {
  switch (by) {
    case "added":
      return entry.createdAt;
    case "name":
      return folded(entry.name);
    case "size":
      return entry.totalBytes ?? null;
    case "state":
      return STATE_RANK[entry.state];
    case "checksum":
      return checksumRank(entry);
    case "position":
      return positionOf(entry);
  }
}

/** Strings by code point, not UTF-16 unit, as the engine compares them. */
function compareText(left: string, right: string): number {
  const leftPoints = Array.from(left, (character) => character.codePointAt(0) ?? 0);
  const rightPoints = Array.from(right, (character) => character.codePointAt(0) ?? 0);
  const length = Math.min(leftPoints.length, rightPoints.length);
  for (let index = 0; index < length; index += 1) {
    const step = (leftPoints[index] ?? 0) - (rightPoints[index] ?? 0);
    if (step !== 0) {
      return step;
    }
  }
  return leftPoints.length - rightPoints.length;
}

function compareKeys(left: Key, right: Key): number {
  if (left === null || right === null) {
    return (left === null ? 0 : 1) - (right === null ? 0 : 1);
  }
  if (typeof left === "number" && typeof right === "number") {
    return left - right;
  }
  return compareText(String(left), String(right));
}

function compareAt(sort: ListSort, left: [Key, string], right: [Key, string]): number {
  const ascending = compareKeys(left[0], right[0]) || compareIds(left[1], right[1]);
  return sort.direction === "ascending" ? ascending : -ascending;
}

export function sortJobs(entries: readonly JobView[], sort: ListSort | undefined): JobView[] {
  if (sort === undefined) {
    return [...entries].sort((left, right) => compareIds(left.id, right.id));
  }
  return [...entries].sort((left, right) => compareAt(sort, [keyOf(left, sort.by), left.id], [keyOf(right, sort.by), right.id]));
}

function prefix(sort: ListSort): string {
  return `${sort.by}.${sort.direction === "ascending" ? "asc" : "desc"}`;
}

export function cursorOf(entry: JobView, sort: ListSort | undefined): string {
  if (sort === undefined) {
    return entry.id;
  }
  const key = sort.by === "state" ? entry.state : keyOf(entry, sort.by);
  return `${prefix(sort)}.${entry.id}.${key ?? ""}`;
}

/** Whole numbers as the engine parses them: an optional sign, then digits. */
const SIGNED = /^[+-]?\d+$/;
const UNSIGNED = /^\+?\d+$/;

/** The key `text` names in `by`'s order, as the engine reads it; `undefined` when it names none. */
function decodedKey(by: SortField, text: string): Key | undefined {
  switch (by) {
    case "name":
      return text;
    case "added":
      return SIGNED.test(text) ? Number(text) : undefined;
    case "size":
      if (text === "") {
        return null;
      }
      return UNSIGNED.test(text) ? Number(text) : undefined;
    case "state":
      return Object.hasOwn(STATE_RANK, text) ? STATE_RANK[text as JobState] : undefined;
    case "checksum":
      return UNSIGNED.test(text) && Number(text) <= 3 ? Number(text) : undefined;
    case "position":
      return SIGNED.test(text) ? Number(text) : undefined;
  }
}

const anotherOrder = () => refused({ kind: "invalid_params", field: "cursor" }, "cursor is from a list in another order");
const notSent = () => refused({ kind: "invalid_params", field: "cursor" }, "cursor is not one job.list sent");

/** Where a sorted cursor starts: its key and id, refused when it is not one `sort` sends. */
function sortedAt(parts: readonly string[], sort: ListSort): [Key, string] {
  if (parts.length < 4 || `${parts[0]}.${parts[1]}` !== prefix(sort)) {
    throw anotherOrder();
  }
  const key = decodedKey(sort.by, parts.slice(3).join("."));
  const id = parts[2] ?? "";
  if (key === undefined || !isJobId(id)) {
    throw notSent();
  }
  return [key, id];
}

/** The first index whose job is past the cursor: `sorted` is in the cursor's order, so those past it are all at its end. */
function firstAfter(sorted: readonly JobView[], isPast: (entry: JobView) => boolean): number {
  let low = 0;
  let high = sorted.length;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (isPast(sorted[middle] as JobView)) {
      high = middle;
    } else {
      low = middle + 1;
    }
  }
  return low;
}

/** The jobs after `cursor` in `sorted`, which is in `sort`'s order; a cursor of another order, or a malformed one, is refused. */
export function afterCursor(sorted: readonly JobView[], cursor: string, sort: ListSort | undefined): JobView[] {
  const parts = cursor.split(".");
  if (sort !== undefined) {
    const at = sortedAt(parts, sort);
    return sorted.slice(firstAfter(sorted, (entry) => compareAt(sort, [keyOf(entry, sort.by), entry.id], at) > 0));
  }
  if (parts.length >= 4) {
    throw anotherOrder();
  }
  if (!isJobId(cursor)) {
    throw notSent();
  }
  return sorted.slice(firstAfter(sorted, (entry) => compareIds(entry.id, cursor) > 0));
}
