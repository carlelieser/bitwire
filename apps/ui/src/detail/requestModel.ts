// What the Request tab lists: the saved options as the engine reports them,
// names and counts, never a value (ARCHITECTURE §9.2), worded as the editor words them.

import type { JobView, ProbeResponse, RequestView, ResponseHeader } from "../engine/rpc.gen";
import { formatRate } from "../limits/rate";
import { savedOf, savedSummary } from "../request/model";
import { linkWithoutLogin } from "../request/signIn";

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

/** The job's own limit as the app writes a speed it only shows: "5 MB/s", "100 GB/s", or "None" when it has none. */
function limitText(bytesPerSecond: number | undefined): string {
  return bytesPerSecond === undefined ? "None" : formatRate(bytesPerSecond);
}

/** The tab's rows for a job and what `job.get` reported of its options. */
export function requestRows(job: Pick<JobView, "input" | "maxConnections" | "downloadLimit">, view: RequestView): RequestRow[] {
  const saved = savedOf(job, view);
  return [
    machine("Link", linkWithoutLogin(job.input)),
    ...(view.method === undefined ? [] : [machine("Method", view.method)]),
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

/** A line of the last response: the header's name, then its value. */
export interface ResponseLine {
  name: string;
  text: string;
}

export const CUT = "(cut)";

/** "(sent 3 times)" for a name the server repeated; nothing for one line. */
function repeats(header: ResponseHeader): string {
  return header.count === undefined ? "" : ` (sent ${header.count} times)`;
}

/** The headers whose value the engine kept, in its order; one that may hold a secret is in [withheldText]. */
export function responseLines(response: ProbeResponse): ResponseLine[] {
  return response.headers
    .filter((header) => header.value !== undefined)
    .map((header) => ({
      name: header.name,
      text: `${header.value ?? ""}${header.isValueCut === true ? ` ${CUT}` : ""}${repeats(header)}`,
    }));
}

/** One line for every header whose value is not shown: "2 headers hold values that are not shown: a, b (sent 70 times)." */
export function withheldText(response: ProbeResponse): string | undefined {
  const withheld = response.headers.filter((header) => header.value === undefined);
  if (withheld.length === 0) {
    return undefined;
  }
  const names = withheld.map((header) => `${header.name}${repeats(header)}`).join(", ");
  const subject = withheld.length === 1 ? "1 header holds a value that is not shown" : `${withheld.length} headers hold values that are not shown`;
  return `${subject}: ${names}.`;
}

/** "3 more headers are not listed."; nothing when every header is. */
export function omittedText(response: ProbeResponse): string | undefined {
  const count = response.omittedHeaders ?? 0;
  return count === 0 ? undefined : `${count} more ${count === 1 ? "header is" : "headers are"} not listed.`;
}

export const LOADING = "Loading the request.";
