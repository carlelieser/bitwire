// What the detail pane says about the selected jobs (FEATURES §5 "Detail pane").

import type { ConnectionView, JobView } from "../engine/rpc.gen";
import type { Command } from "../jobs/commands";
import { formatSize, type SizeBase, type ViewState, viewState } from "../jobs/format";
import type { Row } from "../jobs/table";

/** The alert at the top of Overview, and the one thing that may fix it. */
export interface Problem {
  text: string;
  action?: { label: string; does: Command | "updateLink" };
}

const RETRY = { label: "Retry", does: "retry" } as const;
const UPDATE_LINK = { label: "Update link…", does: "updateLink" } as const;

const PAUSED: Partial<Record<string, Problem>> = {
  disk_full: { text: "The disk is full.", action: { label: "Resume", does: "resume" } },
  adapter_disabled: { text: "Paused because its downloader is turned off." },
  input_required: { text: "The download needs more information." },
};

const FAILED: Partial<Record<string, Problem>> = {
  auth_required: { text: "The server needs a sign-in.", action: RETRY },
  link_expired: { text: "The link no longer works.", action: UPDATE_LINK },
  no_source: { text: "The link no longer works.", action: UPDATE_LINK },
  checksum_mismatch: { text: "The file doesn't match its checksum.", action: { label: "Re-download", does: "restart" } },
  remote_changed: { text: "The file changed on the server.", action: { label: "Re-download", does: "restart" } },
  network: { text: "The connection to the server failed.", action: RETRY },
  http_status: { text: "The server answered with an error.", action: RETRY },
  tls: { text: "Bitwire couldn't make a secure connection to the server.", action: RETRY },
  storage: { text: "Bitwire couldn't write the file.", action: RETRY },
};

/** Failed jobs, and paused jobs that wait on something other than the user's own pause. */
export function problem(job: Pick<JobView, "state" | "pausedReason" | "error">): Problem | undefined {
  if (job.state === "paused") {
    return PAUSED[job.pausedReason ?? ""];
  }
  if (job.state !== "failed") {
    return undefined;
  }
  return FAILED[job.error?.kind ?? ""] ?? { text: "The download failed.", action: RETRY };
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

/** "120.0–184.0 MB" when both ends share a unit, else both units. */
export function formatRange(start: number, end: number, base: SizeBase): string {
  const [from, to] = [formatSize(start, base), formatSize(end, base)];
  const [value, unit] = from.split(" ");
  return unit === to.split(" ")[1] ? `${value}–${to}` : `${from}–${to}`;
}

export function connectionStatus(connection: ConnectionView): string {
  if (connection.bytesPerSecond === 0) {
    return "Waiting for data";
  }
  return connection.isRacer ? "Racing a slow connection" : "Downloading";
}
