// What the Log tab says for each entry (FEATURES §5 "Detail pane", Log),
// built from the entry's kind and fields.

import { algorithmLabel } from "../checksum/algorithm";
import type { LogEntryView, PausedReason, StorageErrorKind } from "../engine/rpc.gen";
import failureDetails from "../jobs/failureDetails.json";
import { formatSize, type SizeBase } from "../jobs/format";
import { message } from "../i18n";

export interface Wording {
  sizeBase: SizeBase;
  /** An IANA time zone; the system's when absent. */
  zone?: string;
  /** A BCP 47 locale for dates and lists; the system's when absent. */
  locale?: string;
  /** Unix seconds; a time on another day than this one names its date. */
  now: number;
}

/** Keyed by the engine's text, which may be newer than this table. */
const PAUSE_REASONS: ReadonlyMap<string, string> = new Map<PausedReason, string>([
  ["all", "detail-log-pause-all"],
  ["queue", "detail-log-pause-queue"],
  ["disk_full", "detail-log-pause-disk-full"],
  ["adapter_disabled", "detail-log-pause-adapter"],
  ["input_required", "detail-log-pause-input"],
]);

const STORAGE_REASONS: ReadonlyMap<string, string> = new Map<StorageErrorKind, string>([
  ["no_space", "detail-log-storage-no-space"],
  ["permission_denied", "detail-log-storage-permission"],
  ["not_found", "detail-log-storage-not-found"],
  ["already_exists", "detail-log-storage-exists"],
]);

/** Keyed by the engine's text, worded as the State column words it. */
const FAILURE_DETAILS: Readonly<Record<string, string>> = failureDetails;

export function unknownEvent(): string {
  return message("detail-log-unknown-event");
}

export function earlierRemoved(): string {
  return message("detail-log-earlier-removed");
}

export function skippedEntries(count: number): string {
  return message("detail-log-skipped-entries", { count });
}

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

export function clockTime(at: number, zone?: string): string {
  return formatter("time", { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" }, "en-GB", zone).format(at * 1000);
}

export function dayKey(at: number, zone?: string): string {
  return formatter("day", { year: "numeric", month: "2-digit", day: "2-digit" }, "en-CA", zone).format(at * 1000);
}

export function dayLabel(at: number, zone?: string, locale?: string): string {
  return formatter("label", { dateStyle: "medium" }, locale, zone).format(at * 1000);
}

export function momentText(at: number, wording: Pick<Wording, "zone" | "locale" | "now">): string {
  const isToday = dayKey(at, wording.zone) === dayKey(wording.now, wording.zone);
  return isToday ? clockTime(at, wording.zone) : `${dayLabel(at, wording.zone, wording.locale)} ${clockTime(at, wording.zone)}`;
}

type Failed = Extract<LogEntryView, { kind: "failed" }>;
type ConnectionFailed = Extract<LogEntryView, { kind: "connection_failed" }>;

function failedText(entry: Failed): string {
  const detail = entry.detail === undefined ? undefined : FAILURE_DETAILS[entry.detail];
  if (detail !== undefined) {
    return message("detail-log-failed-detail", { detail });
  }
  if (entry.error === "internal") {
    return entry.message === undefined ? message("detail-log-failed-internal") : message("detail-log-failed-internal-detail", { message: entry.message });
  }
  if (entry.storage === undefined) {
    return entry.message === undefined ? message("detail-log-failed") : message("detail-log-failed-reason", { reason: entry.message });
  }
  const reasonId = STORAGE_REASONS.get(entry.storage.kind);
  const reason = reasonId === undefined ? entry.message : message(reasonId);
  const written = message("detail-log-failed-write", { file: entry.storage.file ?? message("detail-log-failed-file-fallback") });
  return reason === undefined ? written : message("detail-log-failed-write-reason", { written, reason });
}

function connectionFailedText(entry: ConnectionFailed, wording: Wording): string {
  if (entry.count <= 1) {
    return message("detail-log-connection-failed-one", { message: entry.message });
  }
  return message("detail-log-connection-failed-many", { count: entry.count, from: momentText(entry.firstAt, wording), to: momentText(entry.at, wording), message: entry.message });
}

function sizeText(totalBytes: number | undefined, sizeBase: SizeBase): string {
  return totalBytes === undefined ? message("detail-log-size-unknown") : formatSize(totalBytes, sizeBase);
}

function algorithmList(algorithms: readonly string[], locale: string | undefined): string {
  return new Intl.ListFormat(locale, { type: "conjunction" }).format(algorithms.map(algorithmLabel));
}

const FIXED_IDS: ReadonlyMap<string, string> = new Map(Object.entries({
  added: "detail-log-added",
  started: "detail-log-started",
  offline: "detail-log-offline",
  resumed: "detail-log-resumed",
  verifying: "detail-log-verifying",
  completed: "detail-log-completed",
  stopped: "detail-log-stopped",
  interrupted: "detail-log-interrupted",
  retried: "detail-log-retried",
  link_updated: "detail-log-link-updated",
}));

function fieldText(entry: LogEntryView, wording: Wording): string | undefined {
  switch (entry.kind) {
    case "redirected":
      return message("detail-log-redirected", { to: entry.to });
    case "downloading":
      return message(entry.hasRanges ? "detail-log-downloading-resumable" : "detail-log-downloading", { size: sizeText(entry.totalBytes, wording.sizeBase) });
    case "connection_failed":
      return connectionFailedText(entry, wording);
    case "retrying":
      return message("detail-log-retrying", { message: entry.message, at: momentText(entry.retryAt, wording) });
    case "host_busy":
      return message("detail-log-host-busy", { at: momentText(entry.retryAt, wording) });
    case "paused":
      { const pauseId = PAUSE_REASONS.get(entry.reason); return pauseId === undefined ? message("detail-log-paused") : message(pauseId); }
    case "verified":
      return message("detail-log-verified", { algorithms: algorithmList(entry.algorithms, wording.locale) });
    case "checksum_mismatch":
      return message("detail-log-checksum-mismatch", { algorithm: algorithmLabel(entry.algorithm) });
    case "failed":
      return failedText(entry);
    default:
      return undefined;
  }
}

export function describe(entry: LogEntryView, wording: Wording): string {
  const fixedId = FIXED_IDS.get(entry.kind);
  return (fixedId === undefined ? undefined : message(fixedId)) ?? fieldText(entry, wording) ?? unknownEvent();
}
