import type { CountExpiredResult, CountRange, JobView, RetentionRule } from "../engine/rpc.gen";
import { refused } from "./refusals";

const DAY = 86_400;
const DAYS: CountRange = { unit: "days", min: 1, max: 36_500 };
const ITEMS: CountRange = { unit: "items", min: 1, max: 1_000_000 };

/** A wall clock the engine does not believe yet: what more a count of days would remove, and how long it still watches. */
export interface ClockWatch {
  more: number;
  remainingSeconds: number;
}

type Retention = { kind: "forever" } | { kind: "days"; count: number } | { kind: "items"; count: number };

function refusal(rule: RetentionRule, reason: string) {
  return refused({ kind: "invalid_input", field: "history.retention", rule }, `history.retention ${reason}`);
}

function inRange(range: CountRange, count: number): number {
  if (count > range.max) {
    throw refusal({ name: "tooLarge", range }, `expected from ${range.min} to ${range.max} ${range.unit}`);
  }
  if (count < range.min) {
    throw refusal({ name: "tooSmall", range }, `expected from ${range.min} to ${range.max} ${range.unit}`);
  }
  return count;
}

function counted(range: CountRange, digits: string): Retention {
  if (!/^-?\d+$/.test(digits)) {
    const isNumber = /^-?\d*\.\d+$/.test(digits);
    throw refusal(isNumber ? { name: "notACount" } : { name: "notARetention" }, isNumber ? "expected a whole number" : "expected forever, a number of days such as 30d, or a number of downloads such as 500 items");
  }
  return { kind: range.unit, count: inRange(range, Number(digits)) };
}

function parsed(retention: string): Retention {
  const text = retention.trim().toLowerCase();
  const days = /^(.*?)\s*d$/.exec(text)?.[1];
  const items = /^(.*?)\s*items?$/.exec(text)?.[1];
  if (text === "forever") {
    return { kind: "forever" };
  }
  if (days !== undefined) {
    return counted(DAYS, days);
  }
  return counted(ITEMS, items ?? text);
}

export function checkedRetention(retention: string): string {
  const policy = parsed(retention);
  if (policy.kind === "forever") {
    return "forever";
  }
  if (policy.kind === "days") {
    return `${policy.count}d`;
  }
  return `${policy.count} ${policy.count === 1 ? "item" : "items"}`;
}

function completions(jobs: readonly JobView[]): number[] {
  return jobs.flatMap((job) => (job.state === "complete" && job.completedAt !== undefined ? [job.completedAt] : []));
}

export function countExpired(jobs: readonly JobView[], retention: string, now: number, watch?: ClockWatch): CountExpiredResult {
  const policy = parsed(retention);
  const done = completions(jobs);
  if (policy.kind === "forever") {
    return { count: 0 };
  }
  if (policy.kind === "items") {
    return { count: Math.max(0, done.length - policy.count) };
  }
  const count = done.filter((at) => at < now - policy.count * DAY).length;
  return watch === undefined ? { count } : { count, pending: { count: count + watch.more, remainingSeconds: watch.remainingSeconds } };
}
