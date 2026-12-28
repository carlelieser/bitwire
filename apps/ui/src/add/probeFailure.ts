import { engineData, reasonOf } from "../engine/errors";
import type { FailureDetail } from "../engine/rpc.gen";
import { message } from "../i18n";
import { failureWords } from "../request/credentials";
import type { Busy } from "./model";

const STATUS_IDS: Readonly<Record<number, string>> = {
  400: "add-probe-status-400",
  401: "add-probe-status-401",
  402: "add-probe-status-402",
  403: "add-probe-status-403",
  404: "add-probe-status-404",
  405: "add-probe-status-405",
  406: "add-probe-status-406",
  407: "add-probe-status-407",
  408: "add-probe-status-408",
  409: "add-probe-status-409",
  410: "add-probe-status-410",
  411: "add-probe-status-411",
  412: "add-probe-status-412",
  413: "add-probe-status-413",
  414: "add-probe-status-414",
  415: "add-probe-status-415",
  416: "add-probe-status-416",
  417: "add-probe-status-417",
  421: "add-probe-status-421",
  422: "add-probe-status-422",
  426: "add-probe-status-426",
  428: "add-probe-status-428",
  429: "add-probe-status-429",
  431: "add-probe-status-431",
  451: "add-probe-status-451",
  500: "add-probe-status-500",
  501: "add-probe-status-501",
  502: "add-probe-status-502",
  503: "add-probe-status-503",
  504: "add-probe-status-504",
  505: "add-probe-status-505",
  511: "add-probe-status-511",
};

const DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  unresolved_host: "add-probe-unresolved-host",
  untrusted_certificate: "add-probe-untrusted-certificate",
};

const CATALOGUED_DETAILS: Readonly<Partial<Record<FailureDetail, string>>> = {
  revoked_certificate: "add-probe-certificate-withdrawn",
  revocation_unknown: "add-probe-certificate-status-unknown",
};

export function isSignInNeeded(error: unknown): boolean {
  return engineData(error)?.error?.kind === "auth_required";
}

export function busyOf(error: unknown): Busy | undefined {
  const data = engineData(error);
  if (data?.kind === "connections_in_use" && data.limit !== undefined) {
    return { kind: "connections", limit: data.limit };
  }
  return data?.kind === "host_busy" && data.retryAt !== undefined ? { kind: "quiet", retryAt: data.retryAt } : undefined;
}

function isNetworkPath(error: unknown): boolean {
  const data = engineData(error);
  return data?.kind === "unsupported_locator" && data.rule?.name === "networkPath";
}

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
  const detailId = cause?.detail === undefined ? undefined : DETAILS[cause.detail];
  if (detailId !== undefined) {
    return message(detailId);
  }
  const worded = failureWords(error);
  if (worded !== undefined) {
    return worded;
  }
  const statusId = cause?.status === undefined ? undefined : STATUS_IDS[cause.status];
  return statusId === undefined ? reasonOf(error) : `${cause?.status} ${message(statusId)}`;
}
