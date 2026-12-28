// What the detail pane says about the selected jobs (FEATURES §5 "Detail pane").

import type { ConnectionView, FailureDetail, JobErrorView, JobView } from "../engine/rpc.gen";
import { message, sentence, type Words } from "../i18n";
import type { Command } from "../jobs/commands";
import { formatSize, type SizeBase, type ViewState, viewState } from "../jobs/format";
import type { Row } from "../jobs/table";
import { askedKinds, askOf, isSignInRequest } from "../signin/ask";

export type Fix = Command | "updateLink" | "signIn" | "proxySettings";

export interface Problem {
  text: Words;
  action?: { label: string; does: Fix };
}

export interface ProblemFacts {
  isProxyModeByPolicy?: boolean;
  isProxyManual?: boolean | undefined;
}

function retryAction(): Problem["action"] {
  return { label: message("detail-problem-retry"), does: "retry" };
}
function updateLinkAction(): Problem["action"] {
  return { label: message("detail-problem-update-link"), does: "updateLink" };
}
function signInAction(): Problem["action"] {
  return { label: message("detail-problem-sign-in"), does: "signIn" };
}
function pausedProblem(reason: string | undefined): Problem | undefined {
  if (reason === "adapter_disabled") return { text: message("detail-problem-paused-adapter") };
  if (reason === "input_required") return { text: message("detail-problem-paused-input") };
  return undefined;
}
/** A sign-in saved from the sheet whose retry failed: the failure the job still reports is answered, the retry is what is left. */
export function signInSaved(): Problem {
  return { text: message("detail-problem-sign-in-saved"), action: retryAction() };
}
function notSent(): Problem {
  return { text: message("detail-problem-not-sent") };
}
function nameClash(): Problem {
  return { text: message("detail-problem-file-exists"), action: retryAction() };
}
function failedProblem(kind: string): Problem | undefined {
  switch (kind) {
    case "link_expired":
    case "no_source":
      return { text: message("detail-problem-link-expired"), action: updateLinkAction() };
    case "file_exists":
      return nameClash();
    case "checksum_mismatch":
      return { text: message("detail-problem-checksum-mismatch"), action: { label: message("detail-problem-redownload"), does: "restart" } };
    case "remote_changed":
      return { text: message("detail-problem-remote-changed"), action: { label: message("detail-problem-redownload"), does: "restart" } };
    case "internal":
      return { text: message("detail-problem-internal"), action: retryAction() };
    default:
      return undefined;
  }
}

/** A torrent's text leaves out renaming. */
function namesExhausted(job: Partial<Pick<JobView, "name" | "input">>): Problem {
  const kind = /^magnet:/i.test(job.input ?? "") ? "torrent" : "other";
  return { text: sentence("detail-names-exhausted", { name: job.name ?? "", kind }), action: retryAction() };
}

/** **Retry** is the pane's own button, beside the alert's one action (DESIGN §4.3). */
function proxyNotSet(facts: ProblemFacts): Problem {
  const text = message(facts.isProxyModeByPolicy === true ? "detail-proxy-not-set-by-policy" : "detail-proxy-not-set");
  return { text, action: { label: message("detail-open-proxy-settings"), does: "proxySettings" } };
}

function linkHost(input: string | undefined): string {
  const link = input ?? "";
  return URL.canParse(link) ? new URL(link).hostname : link;
}

function certificate(detail: FailureDetail | undefined, input: string | undefined): Problem | undefined {
  if (detail === "revoked_certificate") {
    return { text: sentence("detail-certificate-withdrawn", { host: linkHost(input) }) };
  }
  if (detail === "revocation_unknown") {
    return { text: sentence("detail-certificate-status-unknown", { host: linkHost(input) }) };
  }
  return undefined;
}

function failedDetailProblem(detail: FailureDetail): Problem | undefined {
  switch (detail) {
    case "conflict_skip":
      return { text: message("detail-problem-conflict-skip"), action: retryAction() };
    case "conflict_fail":
      return nameClash();
    case "folder_in_the_way":
      return { text: message("detail-problem-folder-in-the-way"), action: retryAction() };
    case "credentials_unavailable":
      return { text: message("detail-problem-credentials-unavailable"), action: retryAction() };
    case "credentials_unreadable":
      return { text: message("detail-problem-credentials-unreadable") };
    case "sign_in_not_sent":
      return notSent();
    case "proxy_sign_in_needed":
      return { text: message("detail-problem-proxy-sign-in") };
    default:
      return undefined;
  }
}

/** For another site, `sign_in_not_sent`'s words: nothing typed would reach it. */
function signIn(error: JobErrorView, link: string): Problem {
  const text = message(error.detail === "sign_in_rejected" ? "detail-problem-sign-in-rejected" : "detail-problem-sign-in-needed");
  if (askOf(error, link) !== undefined) {
    return { text, action: signInAction() };
  }
  return askedKinds(error).length === 0 ? { text: message("detail-problem-sign-in-unanswerable") } : notSent();
}

const UNEXPLAINED_IDS: Partial<Record<string, string>> = {
  network: "detail-problem-connection-failed",
  http_status: "detail-problem-server-error",
  tls: "detail-problem-tls",
  storage: "detail-problem-storage",
};

export function fileReplaced(): string {
  return message("detail-problem-file-replaced");
}

export function replaces(): string {
  return message("detail-problem-replaces");
}

export function isReplacing(job: Pick<JobView, "conflict" | "state">): boolean {
  return job.conflict === "overwrite" && job.state !== "complete" && job.state !== "failed";
}

function diskFull(job: Pick<JobView, "diskFull">, base: SizeBase): Problem {
  const action = { label: message("detail-problem-resume"), does: "resume" } as const;
  const full = job.diskFull;
  if (full?.dataFolder === true) {
    const text = full.volume === undefined ? message("detail-data-folder-full-unknown") : message("detail-data-folder-full", { volume: full.volume });
    return { text, action };
  }
  if (full?.volume === undefined) {
    return { text: message("detail-problem-disk-full"), action };
  }
  if (full.neededBytes === undefined) {
    return { text: message("detail-problem-volume-full", { volume: full.volume }), action };
  }
  return { text: message("detail-problem-volume-needs", { volume: full.volume, needed: formatSize(full.neededBytes, base) }), action };
}

/** A 403 on an `http` link under a manual proxy: the proxy's refusal can't yet be told from the site's (#390). Read from the status the engine reports, never from the message's text. */
function isProxyRefusalLikely(job: Pick<JobView, "error"> & Partial<Pick<JobView, "input">>, facts: ProblemFacts): boolean {
  return facts.isProxyManual === true && job.error?.httpStatus === 403 && /^http:/i.test(job.input ?? "");
}

export function problem(job: Pick<JobView, "state" | "pausedReason" | "diskFull" | "error"> & Partial<Pick<JobView, "input" | "name" | "lastError">>, base: SizeBase, facts: ProblemFacts = {}): Problem | undefined {
  if (job.state === "paused") {
    return job.pausedReason === "disk_full" ? diskFull(job, base) : pausedProblem(job.pausedReason);
  }
  if (job.state === "waiting") {
    return job.lastError?.detail === "proxy_not_set" ? proxyNotSet(facts) : undefined;
  }
  if (job.state !== "failed") {
    return undefined;
  }
  const kind = job.error?.kind ?? "";
  const detail = job.error?.detail;
  if (job.error !== undefined && isSignInRequest(job.error)) {
    return signIn(job.error, job.input ?? "");
  }
  if (detail === "names_exhausted") {
    return namesExhausted(job);
  }
  if (detail === "file_in_the_way") {
    return { text: message("detail-file-in-the-way"), action: retryAction() };
  }
  if (detail === "proxy_not_set") {
    return proxyNotSet(facts);
  }
  const worded = certificate(detail, job.input) ?? (detail === undefined ? undefined : failedDetailProblem(detail)) ?? failedProblem(kind);
  const unexplainedId = UNEXPLAINED_IDS[kind];
  const fallback = worded ?? { text: job.error?.message ?? (unexplainedId === undefined ? message("detail-problem-failed") : message(unexplainedId)), action: retryAction() };
  if (isProxyRefusalLikely(job, facts)) {
    return { ...fallback, text: `${fallback.text} ${message("detail-proxy-may-refuse")}` };
  }
  return fallback;
}

export function resumable(job: Pick<JobView, "hasRanges">): string | undefined {
  if (job.hasRanges === undefined) {
    return undefined;
  }
  return job.hasRanges ? message("detail-resumable-yes") : message("detail-resumable-no");
}

/** `now` is in Unix seconds. */
export function runSeconds(job: Pick<JobView, "elapsedSeconds" | "startedAt">, now: number): number {
  const current = job.startedAt === undefined ? 0 : Math.max(0, now - job.startedAt);
  return (job.elapsedSeconds ?? 0) + current;
}

/** Times are whole seconds, so the divisor is at least one. */
export function averageSpeed(job: Pick<JobView, "completedBytes" | "elapsedSeconds">): number {
  return job.completedBytes / Math.max(1, job.elapsedSeconds ?? 0);
}

export interface Combined {
  completedBytes: number;
  /** Absent when any job's size is unknown. */
  totalBytes?: number;
  states: { state: ViewState; count: number }[];
}

const STATE_ORDER: readonly ViewState[] = ["downloading", "queued", "waiting", "paused", "completed", "failed"];

export function combine(rows: readonly Row[]): Combined {
  const states = rows.map((row) => viewState(row.job.state));
  const sizes = rows.map((row) => row.job.totalBytes);
  const known = sizes.filter((size) => size !== undefined);
  return {
    completedBytes: rows.reduce((sum, row) => sum + row.job.completedBytes, 0),
    ...(known.length === sizes.length ? { totalBytes: known.reduce((sum, size) => sum + size, 0) } : {}),
    states: STATE_ORDER.map((state) => ({ state, count: states.filter((each) => each === state).length })).filter(({ count }) => count > 0),
  };
}

/** Ranges waiting out a retry backoff are not counted as open. */
export function connectionSummary(connections: readonly ConnectionView[], job: Pick<JobView, "targetConnections" | "hostConnectionLimit">): string {
  const open = connections.filter((connection) => connection.status !== "retrying").length;
  const of = job.targetConnections;
  const counted = of === undefined ? `${open} ` : `${open} of ${of} `;
  const noun = (of ?? open) === 1 ? message("detail-connection-noun-one") : message("detail-connection-noun-many");
  const base = `${counted}${noun}`;
  const limit = job.hostConnectionLimit;
  return limit === undefined ? base : message("detail-connection-limit", { counted: base, limit });
}

export function formatRange(start: number, end: number, base: SizeBase): string {
  const [from, to] = [formatSize(start, base), formatSize(end, base)];
  const [value, unit] = from.split(" ");
  return unit === to.split(" ")[1] ? `${value}–${to}` : `${from}–${to}`;
}

const CONNECTION_STATUS_IDS: Record<ConnectionView["status"], string> = {
  connecting: "detail-connection-status-connecting",
  downloading: "detail-connection-status-downloading",
  stalled: "detail-connection-status-stalled",
  retrying: "detail-connection-status-retrying",
};

export function connectionStatus(connection: ConnectionView): string {
  const isRacing = connection.status === "downloading" && connection.isRacer;
  return isRacing ? message("detail-connection-racing") : message(CONNECTION_STATUS_IDS[connection.status]);
}
