// Reads one job's saved request options with `job.get`, one call at a time,
// trying again after a failed read (the keychain may be locked for now).

import type { EngineApi, RequestView } from "../engine/rpc.gen";
import { failureDetail } from "../request/credentials";
import { createBackoff } from "./retry";

export const KEYCHAIN_RETRIES = 3;

export interface RequestListener {
  onRequest: (request: RequestView) => void;
  onFailure: (error: unknown) => void;
}

type Outcome = { request: RequestView } | { error: unknown };

async function attempt(api: Pick<EngineApi, "jobGet">, id: string): Promise<Outcome> {
  try {
    const job = await api.jobGet({ id, include: ["request"] });
    return { request: job.request ?? {} };
  } catch (error: unknown) {
    return { error };
  }
}

/** A key that cannot be read stays unreadable, so only the person asks again; a locked keychain may be unlocked soon, a few times over. */
function mayRetry(detail: string | undefined, lockedFailures: number): boolean {
  if (detail === "credentials_unreadable") {
    return false;
  }
  return detail !== "credentials_unavailable" || lockedFailures <= KEYCHAIN_RETRIES;
}

export function watchRequest(api: Pick<EngineApi, "jobGet">, id: string, listener: RequestListener): () => void {
  let isStopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let nextRetry = createBackoff();
  /** Failures in a row that said the keychain is locked; a different failure starts the count, and the delays, again. */
  let lockedFailures = 0;
  const read = async () => {
    const outcome = await attempt(api, id);
    if (isStopped) {
      return;
    }
    if ("request" in outcome) {
      listener.onRequest(outcome.request);
      return;
    }
    const detail = failureDetail(outcome.error);
    const wasLocked = lockedFailures > 0;
    lockedFailures = detail === "credentials_unavailable" ? lockedFailures + 1 : 0;
    if (wasLocked !== lockedFailures > 0) {
      nextRetry = createBackoff();
    }
    if (mayRetry(detail, lockedFailures)) {
      timer = setTimeout(() => void read(), nextRetry());
    }
    listener.onFailure(outcome.error);
  };
  void read();
  return () => {
    isStopped = true;
    clearTimeout(timer);
  };
}
