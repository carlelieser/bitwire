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

/** Rounded down so 100% means finished. */
export function percent(job: Pick<JobView, "completedBytes" | "totalBytes">): number | undefined {
  if (job.totalBytes === undefined || job.totalBytes === 0) {
    return undefined;
  }
  return Math.min(100, Math.floor((job.completedBytes / job.totalBytes) * 100));
}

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
    return message("jobs-format-less-than-min");
  }
  if (minutes < 60) {
    return message("jobs-format-minutes", { minutes });
  }
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    return message("jobs-format-hours-minutes", { hours, minutes: minutes % 60 });
  }
  return message("jobs-format-days-hours", { days: Math.floor(hours / 24), hours: hours % 24 });
}

export function formatRetryIn(seconds: number): string {
  const whole = Math.ceil(seconds);
  return whole < 60 ? message("jobs-format-seconds", { seconds: whole }) : formatEta(whole);
}

export function formatAdded(addedAt: number, now: number, locale?: string): string {
  const elapsed = Math.max(0, now - addedAt);
  if (elapsed < 60) {
    return message("jobs-format-just-now");
  }
  if (elapsed < 3600) {
    return message("jobs-format-min-ago", { minutes: Math.floor(elapsed / 60) });
  }
  if (elapsed < 86_400) {
    return message("jobs-format-hour-ago", { hours: Math.floor(elapsed / 3600) });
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

/** Each job belongs to exactly one sidebar state (FEATURES §5 "Sidebar"). */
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

const VIEW_LABEL_IDS: Record<ViewState, string> = {
  downloading: "jobs-view-label-downloading",
  queued: "jobs-view-label-queued",
  waiting: "jobs-view-label-waiting",
  paused: "jobs-view-label-paused",
  completed: "jobs-view-label-completed",
  failed: "jobs-view-label-failed",
};

export function viewLabel(state: ViewState): string {
  return message(VIEW_LABEL_IDS[state]);
}

const PAUSE_DETAIL_IDS: Partial<Record<PausedReason, string>> = {
  queue: "jobs-pause-detail-queue",
  disk_full: "jobs-pause-detail-disk-full",
  adapter_disabled: "jobs-pause-detail-adapter",
  input_required: "jobs-pause-detail-input",
};

/** Shared with the shell's notifications. */
const ERROR_DETAILS: Record<string, string> = errorDetails;

/** Shared with the shell's notifications; takes precedence over the kind's detail. */
const FAILURE_DETAILS: Record<string, string> = failureDetails;

/** Takes precedence over the JSON details the shell also reads. */
const CATALOGUED_DETAILS: Partial<Record<string, string>> = {
  proxy_not_set: "jobs-failed-proxy-not-set",
  revoked_certificate: "jobs-failed-certificate-withdrawn",
  revocation_unknown: "jobs-failed-certificate-status-unknown",
};

function failedDetail(error: JobView["error"]): string {
  const kind = error?.kind ?? "";
  const id = CATALOGUED_DETAILS[error?.detail ?? ""];
  if (id !== undefined) {
    return message(id);
  }
  return FAILURE_DETAILS[error?.detail ?? ""] ?? ERROR_DETAILS[kind] ?? kind.replaceAll("_", " ");
}

export type Tone = "normal" | "warning" | "danger";

function waitingLabel(retryAt: number | undefined, now: number | undefined): string {
  const label = message("jobs-view-label-waiting");
  const secondsToRetry = retryAt === undefined || now === undefined ? 0 : retryAt - now;
  return secondsToRetry > 0 ? message("jobs-format-retry-in", { label, time: formatRetryIn(secondsToRetry) }) : label;
}

export function stateText(job: Pick<JobView, "state" | "pausedReason" | "error" | "retryAt">, now?: number): { label: string; tone: Tone } {
  if (job.state === "waiting") {
    return { label: waitingLabel(job.retryAt, now), tone: "normal" };
  }
  if (job.state === "verifying") {
    return { label: message("jobs-view-label-verifying"), tone: "normal" };
  }
  if (job.state === "post_processing") {
    return { label: message("jobs-view-label-processing"), tone: "normal" };
  }
  const label = viewLabel(viewState(job.state));
  if (job.state === "failed") {
    const detail = failedDetail(job.error);
    return { label: detail === "" ? label : `${label} · ${detail}`, tone: "danger" };
  }
  const detailId = job.pausedReason === undefined ? undefined : PAUSE_DETAIL_IDS[job.pausedReason];
  const detail = detailId === undefined ? undefined : message(detailId);
  return detail === undefined ? { label, tone: "normal" } : { label: `${label} · ${detail}`, tone: "warning" };
}

export function formatConnections(count: number): string {
  return count > 0 ? String(count) : "";
}
