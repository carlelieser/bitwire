// The Log tab's entries: what a read adds, which levels show, how they copy.

import type { JobLogView, LogEntryView, LogLevel } from "../engine/rpc.gen";
import { dayKey, dayLabel, clockTime, describe, earlierRemoved, skippedEntries, type Wording } from "./logWording";
import { message } from "../i18n";

/** A job keeps its newest entries up to this many (ARCHITECTURE §8.1); the tab holds no more. */
export const LOG_LIMIT = 500;

export const LEVELS: readonly LogLevel[] = ["info", "warning", "error"];

const LEVEL_NAME_IDS: Record<LogLevel, string> = { info: "detail-log-level-info", warning: "detail-log-level-warning", error: "detail-log-level-error" };
export function levelName(level: LogLevel): string {
  return message(LEVEL_NAME_IDS[level]);
}

/** A run of entries dropped between two reads, before the entry with `seq`. */
export interface LogGap {
  seq: number;
  count: number;
}

export interface LogState {
  entries: readonly LogEntryView[];
  hasEarlier: boolean;
  gaps: readonly LogGap[];
}

export const EMPTY_LOG: LogState = { entries: [], hasEarlier: false, gaps: [] };

/** The entries the state does not have yet, in seq order, from a read that may repeat some (ARCHITECTURE §9.2). */
export function newEntries(state: LogState, reply: JobLogView): LogEntryView[] {
  const last = state.entries.at(-1)?.seq ?? -1;
  return reply.entries.filter((entry) => entry.seq > last).sort((first, second) => first.seq - second.seq);
}

/** Whether `entry` is a merged connection failure that takes the place of the newest entry held (ARCHITECTURE §9.2). */
function replacesNewest(newest: LogEntryView | undefined, entry: LogEntryView): boolean {
  return entry.kind === "connection_failed" && entry.count > 1 && newest?.kind === "connection_failed" && newest.error === entry.error;
}

function withEntry(entries: LogEntryView[], entry: LogEntryView): LogEntryView[] {
  return replacesNewest(entries.at(-1), entry) ? [...entries.slice(0, -1), entry] : [...entries, entry];
}

export function mergeLog(state: LogState, reply: JobLogView): LogState {
  const fresh = newEntries(state, reply);
  const entries = fresh.reduce(withEntry, [...state.entries]);
  const isTrimmed = entries.length > LOG_LIMIT;
  const kept = isTrimmed ? entries.slice(-LOG_LIMIT) : entries;
  const first = fresh[0];
  const skipped = reply.skippedCount;
  const hasGap = skipped !== undefined && skipped > 0 && first !== undefined && !replacesNewest(state.entries.at(-1), first);
  const gaps = hasGap && first !== undefined && !state.gaps.some((gap) => gap.seq === first.seq)
    ? [...state.gaps, { seq: first.seq, count: skipped }]
    : [...state.gaps];
  return {
    entries: kept,
    hasEarlier: reply.hasEarlier || isTrimmed,
    gaps: gaps.filter((gap) => kept.some((entry) => entry.seq === gap.seq)),
  };
}

export function filterLevels(entries: readonly LogEntryView[], shown: ReadonlySet<LogLevel>): LogEntryView[] {
  return entries.filter((entry) => shown.has(entry.level));
}

export function dayHeader(previous: LogEntryView | undefined, entry: LogEntryView, wording: Pick<Wording, "zone" | "locale">): string | undefined {
  const isNewDay = previous === undefined || dayKey(previous.at, wording.zone) !== dayKey(entry.at, wording.zone);
  return isNewDay ? dayLabel(entry.at, wording.zone, wording.locale) : undefined;
}

export function logText(entries: readonly LogEntryView[], hasEarlier: boolean, gaps: readonly LogGap[], wording: Wording): string {
  const lines: string[] = [];
  const shownGaps = new Set<number>();
  for (const entry of entries) {
    for (const gap of gaps) {
      if (gap.seq <= entry.seq && !shownGaps.has(gap.seq)) {
        lines.push(skippedEntries(gap.count));
        shownGaps.add(gap.seq);
      }
    }
    lines.push(`${dayKey(entry.at, wording.zone)} ${clockTime(entry.at, wording.zone)} ${entry.level} ${describe(entry, wording)}`);
  }
  return (hasEarlier ? [earlierRemoved(), ...lines] : lines).join("\n");
}

export function announcement(added: readonly LogEntryView[], wording: Wording): string {
  const latest = added.at(-1);
  if (latest === undefined) {
    return "";
  }
  const text = `${levelName(latest.level)}: ${describe(latest, wording)}`;
  return added.length === 1 ? text : message("detail-log-new-entries", { count: added.length, text });
}
