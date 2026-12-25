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

const NAME_CLASH: Problem = { text: `${NAME_HELD}, so the download stopped. ${FIX_NAME}`, action: RETRY };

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

/** A torrent's text leaves out renaming. */
function namesExhausted(job: Partial<Pick<JobView, "name" | "input">>): Problem {
  const kind = /^magnet:/i.test(job.input ?? "") ? "torrent" : "other";
  return { text: sentence("detail-names-exhausted", { name: job.name ?? "", kind }), action: RETRY };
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

const FAILED_DETAIL: Partial<Record<FailureDetail, Problem>> = {
  conflict_skip: { text: `${NAME_HELD}, so the download was skipped. ${FIX_NAME}`, action: RETRY },
  conflict_fail: NAME_CLASH,
  folder_in_the_way: { text: "A folder in the download's folder has this name, and a download never replaces a folder. Move the folder or rename this download with Edit…, then retry.", action: RETRY },
  credentials_unavailable: { text: "Bitwire couldn't reach the system keychain. Unlock it, then retry.", action: RETRY },
  credentials_unreadable: { text: "This download's saved cookies and headers can't be read." },
  sign_in_not_sent: NOT_SENT,
  proxy_sign_in_needed: { text: "The proxy needs a sign-in." },
};

/** For another site, `sign_in_not_sent`'s words: nothing typed would reach it. */
function signIn(error: JobErrorView, link: string): Problem {
  const text = error.detail === "sign_in_rejected" ? "The server refused the sign-in." : "The server needs a sign-in.";
  if (askOf(error, link) !== undefined) {
    return { text, action: SIGN_IN };
  }
  return askedKinds(error).length === 0 ? { text: "The server asked for a sign-in that Bitwire can't answer." } : NOT_SENT;
}

const UNEXPLAINED: Partial<Record<string, string>> = {
  network: "The connection to the server failed.",
  http_status: "The server answered with an error.",
  tls: "Bitwire couldn't make a secure connection to the server.",
  storage: "Bitwire couldn't write the file.",
};

export const FILE_REPLACED = "Another download replaced this file. Open and Reveal are off for this one, and removing it with its file leaves the new file alone.";

export const REPLACES = "Replaces an existing file with the same name.";

export function isReplacing(job: Pick<JobView, "conflict" | "state">): boolean {
  return job.conflict === "overwrite" && job.state !== "complete" && job.state !== "failed";
}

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

/** A 403 on an `http` link under a manual proxy: the proxy's refusal can't yet be told from the site's (#390). */
function isProxyRefusalLikely(job: Pick<JobView, "error"> & Partial<Pick<JobView, "input">>, facts: ProblemFacts): boolean {
  const isForbidden = job.error?.kind === "link_expired" && /\banswered 403\b/.test(job.error.message ?? "");
  return facts.isProxyManual === true && isForbidden && /^http:/i.test(job.input ?? "");
}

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

export function resumable(job: Pick<JobView, "hasRanges">): string | undefined {
  if (job.hasRanges === undefined) {
    return undefined;
  }
  return job.hasRanges ? "Yes" : "No";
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
  const noun = (of ?? open) === 1 ? "connection" : "connections";
  const counted = of === undefined ? `${open} ${noun}` : `${open} of ${of} ${noun}`;
  const limit = job.hostConnectionLimit;
  return limit === undefined ? counted : `${counted} · this host allows ${limit}`;
}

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

export function connectionStatus(connection: ConnectionView): string {
  const isRacing = connection.status === "downloading" && connection.isRacer;
  return isRacing ? "Racing a slow connection" : CONNECTION_STATUS[connection.status];
}
