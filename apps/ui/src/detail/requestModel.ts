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

function limitText(bytesPerSecond: number | undefined): string {
  return bytesPerSecond === undefined ? "None" : formatRate(bytesPerSecond);
}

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

export function requestText(rows: readonly RequestRow[]): string {
  return rows.map((row) => `${row.label}: ${row.text}`).join("\n");
}

export interface ResponseLine {
  name: string;
  text: string;
}

export const CUT = "(cut)";

function repeats(header: ResponseHeader): string {
  return header.count === undefined ? "" : ` (sent ${header.count} times)`;
}

/** A header that may hold a secret has no value here; see [withheldText]. */
export function responseLines(response: ProbeResponse): ResponseLine[] {
  return response.headers
    .filter((header) => header.value !== undefined)
    .map((header) => ({
      name: header.name,
      text: `${header.value ?? ""}${header.isValueCut === true ? ` ${CUT}` : ""}${repeats(header)}`,
    }));
}

export function withheldText(response: ProbeResponse): string | undefined {
  const withheld = response.headers.filter((header) => header.value === undefined);
  if (withheld.length === 0) {
    return undefined;
  }
  const names = withheld.map((header) => `${header.name}${repeats(header)}`).join(", ");
  const subject = withheld.length === 1 ? "1 header holds a value that is not shown" : `${withheld.length} headers hold values that are not shown`;
  return `${subject}: ${names}.`;
}

export function omittedText(response: ProbeResponse): string | undefined {
  const count = response.omittedHeaders ?? 0;
  return count === 0 ? undefined : `${count} more ${count === 1 ? "header is" : "headers are"} not listed.`;
}

export const LOADING = "Loading the request.";
