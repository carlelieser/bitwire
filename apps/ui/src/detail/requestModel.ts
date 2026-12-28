// What the Request tab lists: the saved options as the engine reports them,
// names and counts, never a value (ARCHITECTURE §9.2), worded as the editor words them.

import type { JobView, ProbeResponse, RequestView, ResponseHeader } from "../engine/rpc.gen";
import { formatRate } from "../limits/rate";
import { savedOf, savedSummary } from "../request/model";
import { message } from "../i18n";
import { linkWithoutLogin } from "../request/signIn";

export interface RequestRow {
  label: string;
  text: string;
  /** A machine string, set in the mono face (DESIGN §3). */
  isMonospace: boolean;
  /** Said after the text. */
  note?: string;
}

export function referrerNote(): string {
  return message("detail-request-referrer-note");
}

function plain(label: string, text: string): RequestRow {
  return { label, text, isMonospace: false };
}

function machine(label: string, text: string, note?: string): RequestRow {
  return { label, text, isMonospace: true, ...(note === undefined ? {} : { note }) };
}

function limitText(bytesPerSecond: number | undefined): string {
  return bytesPerSecond === undefined ? message("detail-request-none") : formatRate(bytesPerSecond);
}

export function requestRows(job: Pick<JobView, "input" | "maxConnections" | "downloadLimit">, view: RequestView): RequestRow[] {
  const saved = savedOf(job, view);
  return [
    machine(message("detail-request-link"), linkWithoutLogin(job.input)),
    ...(view.method === undefined ? [] : [machine(message("detail-request-method"), view.method)]),
    saved.userAgent === "" ? plain(message("detail-request-user-agent"), message("detail-request-own")) : machine(message("detail-request-user-agent"), saved.userAgent),
    saved.referrer === "" ? plain(message("detail-request-referrer"), message("detail-request-none")) : machine(message("detail-request-referrer"), saved.referrer, referrerNote()),
    plain(message("detail-request-headers"), savedSummary("header", saved.headerNames, saved.headerNames.length) ?? message("detail-request-none")),
    plain(message("detail-request-cookies"), savedSummary("cookie", saved.cookieNames, saved.cookieCount) ?? message("detail-request-none")),
    plain(message("detail-request-connections"), saved.maxConnections === undefined ? message("detail-request-default") : String(saved.maxConnections)),
    plain(message("detail-request-speed-limit"), limitText(saved.downloadLimit)),
  ];
}

export function requestText(rows: readonly RequestRow[]): string {
  return rows.map((row) => `${row.label}: ${row.text}`).join("\n");
}

export interface ResponseLine {
  name: string;
  text: string;
}

export function cut(): string {
  return message("detail-request-cut");
}

function repeats(header: ResponseHeader): string {
  return header.count === undefined ? "" : ` (sent ${message("detail-request-repeats", { count: header.count })})`;
}

/** A header that may hold a secret has no value here; see [withheldText]. */
export function responseLines(response: ProbeResponse): ResponseLine[] {
  return response.headers
    .filter((header) => header.value !== undefined)
    .map((header) => ({
      name: header.name,
      text: `${header.value ?? ""}${header.isValueCut === true ? ` ${cut()}` : ""}${repeats(header)}`,
    }));
}

export function withheldText(response: ProbeResponse): string | undefined {
  const withheld = response.headers.filter((header) => header.value === undefined);
  if (withheld.length === 0) {
    return undefined;
  }
  const names = withheld.map((header) => `${header.name}${repeats(header)}`).join(", ");
  const subject = withheld.length === 1 ? message("detail-request-withheld-one") : message("detail-request-withheld-many", { count: withheld.length });
  return `${subject}: ${names}.`;
}

export function omittedText(response: ProbeResponse): string | undefined {
  const count = response.omittedHeaders ?? 0;
  return count === 0 ? undefined : count === 1 ? message("detail-request-omitted-one") : message("detail-request-omitted-many", { count });
}

export function loadingText(): string {
  return message("detail-request-loading");
}
