// The Log tab's entries: what a read adds, which levels show, how they copy.

import type { JobLogView, LogEntryView, LogLevel } from "../engine/rpc.gen";
import { dayKey, dayLabel, clockTime, describe, EARLIER_REMOVED, type Wording } from "./logWording";

/** A job keeps its newest entries up to this many (ARCHITECTURE §8.1); the tab holds no more. */
export const LOG_LIMIT = 500;

export const LEVELS: readonly LogLevel[] = ["info", "warning", "error"];

export const LEVEL_NAMES: Record<LogLevel, string> = { info: "Info", warning: "Warning", error: "Error" };

export interface LogState {
  /** Oldest first. */
  entries: readonly LogEntryView[];
  hasEarlier: boolean;
}

export const EMPTY_LOG: LogState = { entries: [], hasEarlier: false };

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

/** The state with the new entries after its own, within the limit. */
export function mergeLog(state: LogState, reply: JobLogView): LogState {
  const entries = newEntries(state, reply).reduce(withEntry, [...state.entries]);
  const isTrimmed = entries.length > LOG_LIMIT;
  return { entries: isTrimmed ? entries.slice(-LOG_LIMIT) : entries, hasEarlier: reply.hasEarlier || isTrimmed };
}

export function filterLevels(entries: readonly LogEntryView[], shown: ReadonlySet<LogLevel>): LogEntryView[] {
  return entries.filter((entry) => shown.has(entry.level));
}

/** The header an entry opens, when it is the first of its day among those shown. */
export function dayHeader(previous: LogEntryView | undefined, entry: LogEntryView, wording: Pick<Wording, "zone" | "locale">): string | undefined {
  const isNewDay = previous === undefined || dayKey(previous.at, wording.zone) !== dayKey(entry.at, wording.zone);
  return isNewDay ? dayLabel(entry.at, wording.zone, wording.locale) : undefined;
}

/** What Copy log puts on the clipboard: the entries shown, a line each. */
export function logText(entries: readonly LogEntryView[], hasEarlier: boolean, wording: Wording): string {
  const lines = entries.map((entry) => `${dayKey(entry.at, wording.zone)} ${clockTime(entry.at, wording.zone)} ${entry.level} ${describe(entry, wording)}`);
  return (hasEarlier ? [EARLIER_REMOVED, ...lines] : lines).join("\n");
}

/** What a screen reader hears when entries arrive. */
export function announcement(added: readonly LogEntryView[], wording: Wording): string {
  const latest = added.at(-1);
  if (latest === undefined) {
    return "";
  }
  const text = `${LEVEL_NAMES[latest.level]}: ${describe(latest, wording)}`;
  return added.length === 1 ? text : `${added.length} new entries. Latest, ${text}`;
}
