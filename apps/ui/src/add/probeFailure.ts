// How a failed probe reads on its row (FEATURES §5 "Add dialog": Probe
// failed). The window words the cases FEATURES gives from the error's data;
// any other failure shows the engine's message as sent.

import { engineData, reasonOf } from "../engine/errors";
import type { FailureDetail } from "../engine/rpc.gen";
import { message } from "../i18n";
import { failureWords } from "../request/credentials";
import type { Busy } from "./model";

/** Reason phrases (RFC 9110 §15, RFC 6585, RFC 7725) of the statuses that fail a download. */
const STATUS_PHRASES: Readonly<Record<number, string>> = {
  400: "Bad Request",
  401: "Unauthorized",
  402: "Payment Required",
  403: "Forbidden",
  404: "Not Found",
  405: "Method Not Allowed",
  406: "Not Acceptable",
  407: "Proxy Authentication Required",
  408: "Request Timeout",
  409: "Conflict",
  410: "Gone",
  411: "Length Required",
  412: "Precondition Failed",
  413: "Content Too Large",
  414: "URI Too Long",
  415: "Unsupported Media Type",
  416: "Range Not Satisfiable",
  417: "Expectation Failed",
  421: "Misdirected Request",
  422: "Unprocessable Content",
  426: "Upgrade Required",
  428: "Precondition Required",
  429: "Too Many Requests",
  431: "Request Header Fields Too Large",
  451: "Unavailable For Legal Reasons",
  500: "Internal Server Error",
  501: "Not Implemented",
  502: "Bad Gateway",
  503: "Service Unavailable",
  504: "Gateway Timeout",
  505: "HTTP Version Not Supported",
  511: "Network Authentication Required",
};

const DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  unresolved_host: "Couldn't resolve host",
  untrusted_certificate: "Certificate not trusted",
};

/** Details the catalogue words, by message id (P-164). */
const CATALOGUED_DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  revoked_certificate: "add-probe-certificate-withdrawn",
  revocation_unknown: "add-probe-certificate-status-unknown",
};

/** Whether the server asked the probe for a sign-in, which a sign-in typed for the row may answer. */
export function isSignInNeeded(error: unknown): boolean {
  return engineData(error)?.error?.kind === "auth_required";
}

/** Why the engine sent no probe (`connections_in_use`, `host_busy`); `undefined` for any other failure. */
export function busyOf(error: unknown): Busy | undefined {
  const data = engineData(error);
  if (data?.kind === "connections_in_use" && data.limit !== undefined) {
    return { kind: "connections", limit: data.limit };
  }
  return data?.kind === "host_busy" && data.retryAt !== undefined ? { kind: "quiet", retryAt: data.retryAt } : undefined;
}

/** Whether the engine refused the row's link as a file that isn't on one of this computer's own drives. */
function isNetworkPath(error: unknown): boolean {
  const data = engineData(error);
  return data?.kind === "unsupported_locator" && data.rule?.name === "networkPath";
}

/** The second line of a failed row. */
export function probeFailure(error: unknown): string {
  if (isNetworkPath(error)) {
    return message("add-probe-not-on-own-drives");
  }
  const cause = engineData(error)?.error;
  if (cause?.kind === "auth_required" && cause.detail === "sign_in_needed") {
    return message("add-probe-sign-in-answer");
  }
  const id = cause?.detail === undefined ? undefined : CATALOGUED_DETAILS[cause.detail];
  if (id !== undefined) {
    return message(id);
  }
  const worded = (cause?.detail === undefined ? undefined : DETAILS[cause.detail]) ?? failureWords(error);
  if (worded !== undefined) {
    return worded;
  }
  const phrase = cause?.status === undefined ? undefined : STATUS_PHRASES[cause.status];
  return phrase === undefined ? reasonOf(error) : `${cause?.status} ${phrase}`;
}
