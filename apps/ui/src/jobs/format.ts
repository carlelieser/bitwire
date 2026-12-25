// How the job list writes numbers, times, and states (DESIGN §2 "Content
// fundamentals", FEATURES §5 "Job list").

import type { JobState, JobView, PausedReason } from "../engine/rpc.gen";
import { message } from "../i18n";
import errorDetails from "./errorDetails.json";
import failureDetails from "./failureDetails.json";

/** Sizes follow the OS: decimal on macOS, binary on Windows and Linux. */
export type SizeBase = 1000 | 1024;

const UNKNOWN = "—";
const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"];

export function sizeBase(platform: string): SizeBase {
  return /mac/i.test(platform) ? 1000 : 1024;
}

export function formatSize(bytes: number | undefined, base: SizeBase): string {
  if (bytes === undefined) {
    return UNKNOWN;
  }
  let value = bytes;
  let unit = 0;
  while (value >= base && unit < UNITS.length - 1) {
    value /= base;
    unit += 1;
  }
  return unit === 0 ? `${value} B` : `${value.toFixed(1)} ${UNITS[unit]}`;
}

export function formatSpeed(bytesPerSecond: number, base: SizeBase): string {
  return `${formatSize(bytesPerSecond, base)}/s`;
}

/** Whole percent, rounded down so 100% means finished. */
export function percent(job: Pick<JobView, "completedBytes" | "totalBytes">): number | undefined {
  if (job.totalBytes === undefined || job.totalBytes === 0) {
    return undefined;
  }
  return Math.min(100, Math.floor((job.completedBytes / job.totalBytes) * 100));
}

/** Seconds left at the current speed; `undefined` when it can't be told. */
export function secondsLeft(job: Pick<JobView, "completedBytes" | "totalBytes">, bytesPerSecond: number): number | undefined {
  if (job.totalBytes === undefined || bytesPerSecond <= 0) {
    return undefined;
  }
  return Math.max(0, job.totalBytes - job.completedBytes) / bytesPerSecond;
}

export function formatEta(seconds: number | undefined): string {
  if (seconds === undefined) {
    return UNKNOWN;
  }
  const minutes = Math.ceil(seconds / 60);
  if (seconds < 60) {
    return "<1 min";
  }
  if (minutes < 60) {
    return `${minutes} min`;
  }
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    return `${hours} h ${minutes % 60} min`;
  }
  return `${Math.floor(hours / 24)} d ${hours % 24} h`;
}

/** Under a minute in seconds, as the spec's "retry in 30 s"; longer waits use the ETA format. */
export function formatRetryIn(seconds: number): string {
  const whole = Math.ceil(seconds);
  return whole < 60 ? `${whole} s` : formatEta(whole);
}

/** Relative within a day, then a localized date. Both times are Unix seconds. */
export function formatAdded(addedAt: number, now: number, locale?: string): string {
  const elapsed = Math.max(0, now - addedAt);
  if (elapsed < 60) {
    return "Just now";
  }
  if (elapsed < 3600) {
    return `${Math.floor(elapsed / 60)} min ago`;
  }
  if (elapsed < 86_400) {
    return `${Math.floor(elapsed / 3600)} h ago`;
  }
  return dateFormat(locale, "date").format(addedAt * 1000);
}

export function formatAbsolute(at: number, locale?: string): string {
  return dateFormat(locale, "dateTime").format(at * 1000);
}

/** Building a formatter costs far more than using one, and rows format at 4 Hz. */
const formats = new Map<string, Intl.DateTimeFormat>();

function dateFormat(locale: string | undefined, style: "date" | "dateTime"): Intl.DateTimeFormat {
  const key = `${locale ?? ""}|${style}`;
  let format = formats.get(key);
  if (format === undefined) {
    const options: Intl.DateTimeFormatOptions = style === "date" ? { dateStyle: "medium" } : { dateStyle: "medium", timeStyle: "short" };
    format = new Intl.DateTimeFormat(locale, options);
    formats.set(key, format);
  }
  return format;
}

/** The name split so the stem truncates and the extension stays visible. */
export function splitName(name: string): { stem: string; extension: string } {
  const compound = /\.tar\.[a-z0-9]{1,4}$/i.exec(name);
  if (compound !== null && compound.index > 0) {
    return { stem: name.slice(0, compound.index), extension: compound[0] };
  }
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || name.length - dot > 8) {
    return { stem: name, extension: "" };
  }
  return { stem: name.slice(0, dot), extension: name.slice(dot) };
}

/** The sidebar states each job belongs to exactly one of (FEATURES §5 "Sidebar"). */
export type ViewState = "downloading" | "queued" | "waiting" | "paused" | "completed" | "failed";

export function viewState(state: JobState): ViewState {
  switch (state) {
    case "queued":
      return "queued";
    case "waiting":
      return "waiting";
    case "paused":
      return "paused";
    case "complete":
      return "completed";
    case "failed":
      return "failed";
    default:
      return "downloading";
  }
}

export const VIEW_LABELS: Record<ViewState, string> = {
  downloading: "Downloading",
  queued: "Queued",
  waiting: "Waiting",
  paused: "Paused",
  completed: "Completed",
  failed: "Failed",
};

const PAUSE_DETAILS: Partial<Record<PausedReason, string>> = {
  queue: "queue paused",
  disk_full: "disk full",
  adapter_disabled: "downloader turned off",
  input_required: "needs input",
};

/** The detail of each job error kind, which the shell's notifications use too; any other kind reads as its words. */
const ERROR_DETAILS: Record<string, string> = errorDetails;

/** The detail of a failure whose `error.detail` has words of its own, before its kind's; the shell's notifications use these too. */
const FAILURE_DETAILS: Record<string, string> = failureDetails;

/** Failure details the catalogue words, by message id, before the JSON the shell reads too (P-130). */
const CATALOGUED_DETAILS: Partial<Record<string, string>> = {
  proxy_not_set: "jobs-failed-proxy-not-set",
  revoked_certificate: "jobs-failed-certificate-withdrawn",
  revocation_unknown: "jobs-failed-certificate-status-unknown",
};

/** What follows the Failed label: the detail's words, else the kind's, else the kind itself. */
function failedDetail(error: JobView["error"]): string {
  const kind = error?.kind ?? "";
  const id = CATALOGUED_DETAILS[error?.detail ?? ""];
  if (id !== undefined) {
    return message(id);
  }
  return FAILURE_DETAILS[error?.detail ?? ""] ?? ERROR_DETAILS[kind] ?? kind.replaceAll("_", " ");
}

export type Tone = "normal" | "warning" | "danger";

/** The waiting label, with the countdown while the retry time is still ahead; `now` is Unix seconds. */
function waitingLabel(retryAt: number | undefined, now: number | undefined): string {
  const label = VIEW_LABELS.waiting;
  const secondsToRetry = retryAt === undefined || now === undefined ? 0 : retryAt - now;
  return secondsToRetry > 0 ? `${label} · retry in ${formatRetryIn(secondsToRetry)}` : label;
}

/** The State column: label, optional detail, and its status color. Pass `now` (Unix seconds) to count down a waiting job. */
export function stateText(job: Pick<JobView, "state" | "pausedReason" | "error" | "retryAt">, now?: number): { label: string; tone: Tone } {
  if (job.state === "waiting") {
    return { label: waitingLabel(job.retryAt, now), tone: "normal" };
  }
  if (job.state === "verifying") {
    return { label: "Verifying", tone: "normal" };
  }
  if (job.state === "post_processing") {
    return { label: "Processing", tone: "normal" };
  }
  const label = VIEW_LABELS[viewState(job.state)];
  if (job.state === "failed") {
    const detail = failedDetail(job.error);
    return { label: detail === "" ? label : `${label} · ${detail}`, tone: "danger" };
  }
  const detail = job.pausedReason === undefined ? undefined : PAUSE_DETAILS[job.pausedReason];
  return detail === undefined ? { label, tone: "normal" } : { label: `${label} · ${detail}`, tone: "warning" };
}

/** The open connections of a downloading job; blank when there are none. */
export function formatConnections(count: number): string {
  return count > 0 ? String(count) : "";
}
