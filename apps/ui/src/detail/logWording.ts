// What the Log tab says for each entry (FEATURES §5 "Detail pane", Log),
// built from the entry's kind and fields.

import { algorithmLabel } from "../checksum/algorithm";
import type { LogEntryView, PausedReason, StorageErrorKind } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "../jobs/format";

export interface Wording {
  sizeBase: SizeBase;
  /** An IANA time zone; the system's when absent. */
  zone?: string;
  /** Unix seconds; a time on another day than this one names its date. */
  now: number;
}

const PAUSE_REASONS: Record<PausedReason, string> = {
  user: "",
  all: " with all downloads",
  queue: " with its queue",
  disk_full: " because the disk is full",
  adapter_disabled: " because a plugin is off",
  input_required: " until you answer",
};

const STORAGE_REASONS: Partial<Record<StorageErrorKind, string>> = {
  no_space: "the disk is full",
  permission_denied: "Bitwire can't write to this folder",
  not_found: "the folder is gone",
  already_exists: "a file of that name is in the way",
};

export const EARLIER_REMOVED = "Earlier entries were removed.";

const clocks = new Map<string, Intl.DateTimeFormat>();

function formatter(key: string, options: Intl.DateTimeFormatOptions, locale: string | undefined, zone: string | undefined): Intl.DateTimeFormat {
  const id = `${key}|${locale ?? ""}|${zone ?? ""}`;
  let format = clocks.get(id);
  if (format === undefined) {
    format = new Intl.DateTimeFormat(locale, { ...options, ...(zone === undefined ? {} : { timeZone: zone }) });
    clocks.set(id, format);
  }
  return format;
}

/** `HH:MM:SS` in the 24-hour clock, for Unix seconds. */
export function clockTime(at: number, zone?: string): string {
  return formatter("time", { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" }, "en-GB", zone).format(at * 1000);
}

/** The day of Unix seconds as `YYYY-MM-DD`, for telling days apart. */
export function dayKey(at: number, zone?: string): string {
  return formatter("day", { year: "numeric", month: "2-digit", day: "2-digit" }, "en-CA", zone).format(at * 1000);
}

/** The header that opens a day: the localized date. */
export function dayLabel(at: number, zone?: string): string {
  return formatter("label", { dateStyle: "medium" }, undefined, zone).format(at * 1000);
}

/** A time in a message: the clock time, with the date when it is not today. */
function momentText(at: number, wording: Wording): string {
  const isToday = dayKey(at, wording.zone) === dayKey(wording.now, wording.zone);
  return isToday ? clockTime(at, wording.zone) : `${dayLabel(at, wording.zone)} ${clockTime(at, wording.zone)}`;
}

type Failed = Extract<LogEntryView, { kind: "failed" }>;
type ConnectionFailed = Extract<LogEntryView, { kind: "connection_failed" }>;

function failedText(entry: Failed): string {
  if (entry.storage === undefined) {
    return entry.message === undefined ? "Failed" : `Failed: ${entry.message}`;
  }
  const reason = STORAGE_REASONS[entry.storage.kind] ?? entry.message;
  return reason === undefined ? "Failed" : `Failed: couldn't write ${entry.storage.file ?? "the file"}: ${reason}`;
}

function connectionFailedText(entry: ConnectionFailed, wording: Wording): string {
  if (entry.count <= 1) {
    return `A connection failed: ${entry.message}. Retrying it.`;
  }
  return `Connections failed ${entry.count} times from ${momentText(entry.firstAt, wording)} to ${momentText(entry.at, wording)}: ${entry.message}. Retrying.`;
}

function sizeText(totalBytes: number | undefined, sizeBase: SizeBase): string {
  return totalBytes === undefined ? "size unknown" : formatSize(totalBytes, sizeBase);
}

function algorithmList(algorithms: readonly string[]): string {
  return new Intl.ListFormat("en", { type: "conjunction" }).format(algorithms.map(algorithmLabel));
}

/** Kinds that say the same thing every time. */
const FIXED: ReadonlyMap<string, string> = new Map(Object.entries({
  added: "Added",
  started: "Started",
  offline: "Waiting for the network.",
  resumed: "Resumed",
  verifying: "Verifying",
  completed: "Completed",
  stopped: "Bitwire quit. Queued again at the next start.",
  interrupted: "Bitwire stopped while this was running. Queued again.",
  retried: "Retried",
  link_updated: "Link updated",
}));

function fieldText(entry: LogEntryView, wording: Wording): string | undefined {
  switch (entry.kind) {
    case "redirected":
      return `Redirected to ${entry.to}`;
    case "downloading":
      return `Downloading ${sizeText(entry.totalBytes, wording.sizeBase)}, ${entry.hasRanges ? "resumable" : "not resumable"}`;
    case "connection_failed":
      return connectionFailedText(entry, wording);
    case "retrying":
      return `${entry.message}. Retrying at ${momentText(entry.retryAt, wording)}.`;
    case "host_busy":
      return `The server asked to wait until ${momentText(entry.retryAt, wording)}.`;
    case "paused":
      return `Paused${PAUSE_REASONS[entry.reason]}`;
    case "verified":
      return `Matches its ${algorithmList(entry.algorithms)} checksum`;
    case "checksum_mismatch":
      return `Doesn't match its ${algorithmLabel(entry.algorithm)} checksum. Downloading again.`;
    case "failed":
      return failedText(entry);
    default:
      return undefined;
  }
}

/** The line for an entry. */
export function describe(entry: LogEntryView, wording: Wording): string {
  return FIXED.get(entry.kind) ?? fieldText(entry, wording) ?? "An event this version doesn't know";
}
