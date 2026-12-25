// What the detail pane says about the selected jobs (FEATURES §5 "Detail pane").

import type { ConnectionView, FailureDetail, JobErrorView, JobView } from "../engine/rpc.gen";
import { message, sentence, type Words } from "../i18n";
import type { Command } from "../jobs/commands";
import { formatSize, type SizeBase, type ViewState, viewState } from "../jobs/format";
import type { Row } from "../jobs/table";
import { askedKinds, askOf, isSignInRequest } from "../signin/ask";

/** What the alert's action does: an engine command, a sheet of the pane's, or Settings → Proxies. */
export type Fix = Command | "updateLink" | "signIn" | "proxySettings";

/** The alert at the top of Overview, and the one thing that may fix it. */
export interface Problem {
  text: Words;
  action?: { label: string; does: Fix };
}

/** What the alert needs to know beyond the job. */
export interface ProblemFacts {
  /** The managed policy sets `proxy.mode`. */
  isProxyModeByPolicy?: boolean;
  /** `proxy.mode` is manual now. */
  isProxyManual?: boolean | undefined;
}

const RETRY = { label: "Retry", does: "retry" } as const;
const UPDATE_LINK = { label: "Update link…", does: "updateLink" } as const;
const SIGN_IN = { label: "Sign in…", does: "signIn" } as const;

const PAUSED: Partial<Record<string, Problem>> = {
  adapter_disabled: { text: "Paused because its downloader is turned off." },
  input_required: { text: "The download needs more information." },
};

/** A sign-in saved from the sheet whose retry failed: the failure the job still reports is answered, the retry is what is left. */
export const SIGN_IN_SAVED: Problem = { text: "The sign-in is saved, but the download wasn't restarted.", action: RETRY };

const NOT_SENT: Problem = { text: "Another site asked for a sign-in. This download's credentials only go to its own site." };

const NAME_HELD = "A file in the folder already has this name";
const FIX_NAME = "Move that file or rename this download with Edit…, then retry.";

/** The conflict failures (FEATURES F-4.2): a name a file or a folder has, which **Retry** checks again. */
const NAME_CLASH: Problem = { text: `${NAME_HELD}, so the download stopped. ${FIX_NAME}`, action: RETRY };

/** Failures with words and a fix of their own; any other shows the engine's message. */
const FAILED: Partial<Record<string, Problem>> = {
  link_expired: { text: "The link no longer works.", action: UPDATE_LINK },
  no_source: { text: "The link no longer works.", action: UPDATE_LINK },
  file_exists: NAME_CLASH,
  checksum_mismatch: { text: "The file doesn't match its checksum.", action: { label: "Re-download", does: "restart" } },
  remote_changed: { text: "The file changed on the server.", action: { label: "Re-download", does: "restart" } },
  internal: {
    text: "This download failed because of a problem in Bitwire, not in its source. Retry it; if it fails again, remove it and add it again. Please report the problem, with the file from Settings → Advanced → Export diagnostics.",
    action: RETRY,
  },
};

/** Every numbered name of the job's is taken (P-36); a torrent's leaves out renaming, which is not built for it yet. */
function namesExhausted(job: Partial<Pick<JobView, "name" | "input">>): Problem {
  const kind = /^magnet:/i.test(job.input ?? "") ? "torrent" : "other";
  return { text: sentence("detail-names-exhausted", { name: job.name ?? "", kind }), action: RETRY };
}

/**
 * Manual proxy mode with no host or port (P-130), in the policy's words when
 * the policy turned it on. **Retry** is the pane's own button, beside the
 * alert's one action (DESIGN §4.3).
 */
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

/** Failures worded from their detail, whatever their kind. */
const FAILED_DETAIL: Partial<Record<FailureDetail, Problem>> = {
  conflict_skip: { text: `${NAME_HELD}, so the download was skipped. ${FIX_NAME}`, action: RETRY },
  conflict_fail: NAME_CLASH,
  folder_in_the_way: { text: "A folder in the download's folder has this name, and a download never replaces a folder. Move the folder or rename this download with Edit…, then retry.", action: RETRY },
  credentials_unavailable: { text: "Bitwire couldn't reach the system keychain. Unlock it, then retry.", action: RETRY },
  credentials_unreadable: { text: "This download's saved cookies and headers can't be read." },
  sign_in_not_sent: NOT_SENT,
  proxy_sign_in_needed: { text: "The proxy needs a sign-in." },
};

/**
 * A server's request for a sign-in: **Sign in…** when the sheet can answer it
 * and the link's credentials would be sent to the site that asked; for another
 * site, the words of `sign_in_not_sent`, since nothing typed would reach it.
 */
function signIn(error: JobErrorView, link: string): Problem {
  const text = error.detail === "sign_in_rejected" ? "The server refused the sign-in." : "The server needs a sign-in.";
  if (askOf(error, link) !== undefined) {
    return { text, action: SIGN_IN };
  }
  return askedKinds(error).length === 0 ? { text: "The server asked for a sign-in that Bitwire can't answer." } : NOT_SENT;
}

/** What to say about the other failures when the engine gave no message. */
const UNEXPLAINED: Partial<Record<string, string>> = {
  network: "The connection to the server failed.",
  http_status: "The server answered with an error.",
  tls: "Bitwire couldn't make a secure connection to the server.",
  storage: "Bitwire couldn't write the file.",
};

/** What a finished download says when another download replaced its file: the file is no longer its own. */
export const FILE_REPLACED = "Another download replaced this file. Open and Reveal are off for this one, and removing it with its file leaves the new file alone.";

/** What a download not yet finished says when it replaces a file of its name. */
export const REPLACES = "Replaces an existing file with the same name.";

/** Whether the job, still to finish, was added with Overwrite. */
export function isReplacing(job: Pick<JobView, "conflict" | "state">): boolean {
  return job.conflict === "overwrite" && job.state !== "complete" && job.state !== "failed";
}

/** The volume, and the room it lacks, when the engine knew them (FEATURES §5 "Overview"). */
function diskFull(job: Pick<JobView, "diskFull">, base: SizeBase): Problem {
  const action = { label: "Resume", does: "resume" } as const;
  const full = job.diskFull;
  if (full?.dataFolder === true) {
    const text = full.volume === undefined ? message("detail-data-folder-full-unknown") : message("detail-data-folder-full", { volume: full.volume });
    return { text, action };
  }
  if (full?.volume === undefined) {
    return { text: "The disk ran out of space.", action };
  }
  if (full.neededBytes === undefined) {
    return { text: `${full.volume} ran out of space.`, action };
  }
  return { text: `${full.volume} is full. Needs ${formatSize(full.neededBytes, base)} more.`, action };
}

/** A 403 on an `http` link while the proxy mode is manual (P-107): Bitwire can't yet tell the proxy's refusal from the site's (#390). The engine's message names the status. */
function isProxyRefusalLikely(job: Pick<JobView, "error"> & Partial<Pick<JobView, "input">>, facts: ProblemFacts): boolean {
  const isForbidden = job.error?.kind === "link_expired" && /\banswered 403\b/.test(job.error.message ?? "");
  return facts.isProxyManual === true && isForbidden && /^http:/i.test(job.input ?? "");
}

/** Failed jobs, paused jobs that wait on something other than the user's own pause, and a job waiting to retry after a manual proxy with no host or port. */
export function problem(job: Pick<JobView, "state" | "pausedReason" | "diskFull" | "error"> & Partial<Pick<JobView, "input" | "name" | "lastError">>, base: SizeBase, facts: ProblemFacts = {}): Problem | undefined {
  if (job.state === "paused") {
    return job.pausedReason === "disk_full" ? diskFull(job, base) : PAUSED[job.pausedReason ?? ""];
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
    return { text: message("detail-file-in-the-way"), action: RETRY };
  }
  if (detail === "proxy_not_set") {
    return proxyNotSet(facts);
  }
  const worded = certificate(detail, job.input) ?? (detail === undefined ? undefined : FAILED_DETAIL[detail]) ?? FAILED[kind];
  if (worded !== undefined && isProxyRefusalLikely(job, facts)) {
    return { ...worded, text: `${worded.text} ${message("detail-proxy-may-refuse")}` };
  }
  return worded ?? { text: job.error?.message ?? UNEXPLAINED[kind] ?? "The download failed.", action: RETRY };
}

/** The Resumable row: "Yes" or "No" from range support, absent until the source answered. */
export function resumable(job: Pick<JobView, "hasRanges">): string | undefined {
  if (job.hasRanges === undefined) {
    return undefined;
  }
  return job.hasRanges ? "Yes" : "No";
}

/** Seconds the job has run, with the run in progress counted up to `now` (Unix seconds). */
export function runSeconds(job: Pick<JobView, "elapsedSeconds" | "startedAt">, now: number): number {
  const current = job.startedAt === undefined ? 0 : Math.max(0, now - job.startedAt);
  return (job.elapsedSeconds ?? 0) + current;
}

/** Bytes per second over the time the job ran; times are whole seconds, so at least one. */
export function averageSpeed(job: Pick<JobView, "completedBytes" | "elapsedSeconds">): number {
  return job.completedBytes / Math.max(1, job.elapsedSeconds ?? 0);
}

/** Several selected jobs taken together. */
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

/** "6 of 8 connections · this host allows 8"; a count the engine did not report is left out. Ranges waiting out a retry backoff are not open. */
export function connectionSummary(connections: readonly ConnectionView[], job: Pick<JobView, "targetConnections" | "hostConnectionLimit">): string {
  const open = connections.filter((connection) => connection.status !== "retrying").length;
  const of = job.targetConnections;
  const noun = (of ?? open) === 1 ? "connection" : "connections";
  const counted = of === undefined ? `${open} ${noun}` : `${open} of ${of} ${noun}`;
  const limit = job.hostConnectionLimit;
  return limit === undefined ? counted : `${counted} · this host allows ${limit}`;
}

/** "120.0–184.0 MB" when both ends share a unit, else both units. */
export function formatRange(start: number, end: number, base: SizeBase): string {
  const [from, to] = [formatSize(start, base), formatSize(end, base)];
  const [value, unit] = from.split(" ");
  return unit === to.split(" ")[1] ? `${value}–${to}` : `${from}–${to}`;
}

const CONNECTION_STATUS: Record<ConnectionView["status"], string> = {
  connecting: "Connecting",
  downloading: "Downloading",
  stalled: "Stalled",
  retrying: "Retrying",
};

/** The Status column, as the engine reports it; a downloading racer says what it races. */
export function connectionStatus(connection: ConnectionView): string {
  const isRacing = connection.status === "downloading" && connection.isRacer;
  return isRacing ? "Racing a slow connection" : CONNECTION_STATUS[connection.status];
}
