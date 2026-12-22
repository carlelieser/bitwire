// What the Request tab lists: the saved options as the engine reports them,
// names and counts, never a value (ARCHITECTURE §9.2), worded as the editor words them.

import type { JobView, RequestView } from "../engine/rpc.gen";
import { rateDraftOf } from "../limits/rateDraft";
import { savedOf, savedSummary } from "../request/model";

export interface RequestRow {
  label: string;
  text: string;
  /** A machine string, set in the mono face (DESIGN §3). */
  isMonospace: boolean;
  /** Said after the text. */
  note?: string;
}

export const REFERRER_NOTE = "Only its site is shown.";

function plain(label: string, text: string): RequestRow {
  return { label, text, isMonospace: false };
}

function machine(label: string, text: string, note?: string): RequestRow {
  return { label, text, isMonospace: true, ...(note === undefined ? {} : { note }) };
}

/** The link without a user name or password, which the engine reports as the person typed the link. */
export function withoutUserinfo(link: string): string {
  const url = URL.parse(link);
  if (url === null || (url.username === "" && url.password === "")) {
    return link;
  }
  url.username = "";
  url.password = "";
  return url.href;
}

/** The job's own limit as the editor's field shows it: "5 MB/s", or "None" when it has none. */
function limitText(bytesPerSecond: number | undefined): string {
  if (bytesPerSecond === undefined) {
    return "None";
  }
  const { amount, unit } = rateDraftOf(bytesPerSecond);
  return `${amount} ${unit}/s`;
}

/** The tab's rows for a job and what `job.get` reported of its options. */
export function requestRows(job: Pick<JobView, "input" | "maxConnections" | "downloadLimit">, view: RequestView): RequestRow[] {
  const saved = savedOf(job, view);
  return [
    machine("Link", withoutUserinfo(job.input)),
    saved.userAgent === "" ? plain("User agent", "Bitwire's own") : machine("User agent", saved.userAgent),
    saved.referrer === "" ? plain("Referrer", "None") : machine("Referrer", saved.referrer, REFERRER_NOTE),
    plain("Headers", savedSummary("header", saved.headerNames, saved.headerNames.length) ?? "None"),
    plain("Cookies", savedSummary("cookie", saved.cookieNames, saved.cookieCount) ?? "None"),
    plain("Connections", saved.maxConnections === undefined ? "Default" : String(saved.maxConnections)),
    plain("Speed limit", limitText(saved.downloadLimit)),
  ];
}

/** What Copy request puts on the clipboard: a line a row, with no value of a header or cookie. */
export function requestText(rows: readonly RequestRow[]): string {
  return rows.map((row) => `${row.label}: ${row.text}`).join("\n");
}

export const LOADING = "Loading the request.";
