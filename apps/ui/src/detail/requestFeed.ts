// Reads one job's saved request options with `job.get`, one call at a time,
// trying again after a failed read (the keychain may be locked for now).

import type { EngineApi, RequestView } from "../engine/rpc.gen";
import { failureDetail } from "../request/credentials";
import { createBackoff } from "./retry";

/** How often a locked keychain is tried again on its own, before the person's own retry or a new reason to read. */
export const KEYCHAIN_RETRIES = 3;

export interface RequestListener {
  /** A read answered; a job with no options answers with none. */
  onRequest: (request: RequestView) => void;
  onFailure: (error: unknown) => void;
}

type Outcome = { request: RequestView } | { error: unknown };

async function attempt(api: EngineApi, id: string): Promise<Outcome> {
  try {
    const job = await api.jobGet({ id, include: ["request"] });
    return { request: job.request ?? {} };
  } catch (error: unknown) {
    return { error };
  }
}

/** A key that cannot be read stays unreadable, so only the person asks again; a locked keychain may be unlocked soon, a few times over. */
function mayRetry(error: unknown, retries: number): boolean {
  const detail = failureDetail(error);
  if (detail === "credentials_unreadable") {
    return false;
  }
  return detail !== "credentials_unavailable" || retries < KEYCHAIN_RETRIES;
}

/** Returns a stop function; nothing is reported after it is called. */
export function watchRequest(api: EngineApi, id: string, listener: RequestListener): () => void {
  let isStopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const nextRetry = createBackoff();
  let retries = 0;
  const read = async () => {
    const outcome = await attempt(api, id);
    if (isStopped) {
      return;
    }
    if ("request" in outcome) {
      listener.onRequest(outcome.request);
      return;
    }
    if (mayRetry(outcome.error, retries)) {
      retries += 1;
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
