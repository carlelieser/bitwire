// The fake engine's `job.list` orders and cursors, by the engine's rules
// (FEATURES §5 "Sorting and order", ARCHITECTURE §9.2): a key, then the
// id, both in the sort's direction; an unknown size below every known
// one; names folded as search words are and compared by code point; a
// cursor of another order refused.

import type { JobView, ListSort, SortField } from "../engine/rpc.gen";
import { refused } from "./refusals";
import { folded } from "./searchWords";

type Key = string | number | null;

function keyOf(entry: JobView, by: SortField): Key {
  switch (by) {
    case "added":
      return entry.createdAt;
    case "name":
      return folded(entry.name);
    case "size":
      return entry.totalBytes ?? null;
    case "state":
      return entry.state;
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
  const ascending = compareKeys(left[0], right[0]) || compareText(left[1], right[1]);
  return sort.direction === "ascending" ? ascending : -ascending;
}

export function sortJobs(entries: readonly JobView[], sort: ListSort | undefined): JobView[] {
  if (sort === undefined) {
    return [...entries];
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
  const key = keyOf(entry, sort.by);
  return `${prefix(sort)}.${entry.id}.${key ?? ""}`;
}

function decodedKey(by: SortField, text: string): Key {
  const isNumber = by === "added" || by === "size";
  if (!isNumber) {
    return text;
  }
  return text === "" ? null : Number(text);
}

/** The jobs after `cursor` in `sorted`, which is in `sort`'s order. */
export function afterCursor(sorted: readonly JobView[], cursor: string, sort: ListSort | undefined): JobView[] {
  const parts = cursor.split(".");
  const isSorted = parts.length >= 4;
  const anotherOrder = refused({ kind: "invalid_params", field: "cursor" }, "cursor is from a list in another order");
  if (sort === undefined) {
    if (isSorted) {
      throw anotherOrder;
    }
    return sorted.slice(sorted.findIndex((entry) => entry.id === cursor) + 1);
  }
  if (!isSorted || `${parts[0]}.${parts[1]}` !== prefix(sort)) {
    throw anotherOrder;
  }
  const at: [Key, string] = [decodedKey(sort.by, parts.slice(3).join(".")), parts[2] ?? ""];
  return sorted.filter((entry) => compareAt(sort, [keyOf(entry, sort.by), entry.id], at) > 0);
}
