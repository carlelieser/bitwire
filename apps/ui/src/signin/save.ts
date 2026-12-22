// Saving a sign-in is one action for the person: the credentials go to the
// job, then the job is retried. A refused update retries nothing; a failed
// retry leaves the credentials saved, and only the retry is tried again.

import { reasonOf } from "../engine/errors";
import type { CredentialsParams, EngineApi } from "../engine/rpc.gen";
import { type CredentialRefusal, refusalOf } from "./credentialRefusal";

/** Where a save got to: both steps, the update refused, or saved with the download not restarted. */
export type SaveOutcome = { step: "restarted" } | { step: "refused"; refusal: CredentialRefusal } | { step: "notRestarted"; reason: string };

/** Retries a job whose credentials are saved. */
export async function restart(api: EngineApi, id: string): Promise<SaveOutcome> {
  try {
    await api.jobRetry({ ids: [id] });
  } catch (error: unknown) {
    return { step: "notRestarted", reason: reasonOf(error) };
  }
  return { step: "restarted" };
}

/** Sends the credentials and then retries the job. */
export async function saveSignIn(api: EngineApi, id: string, credentials: CredentialsParams): Promise<SaveOutcome> {
  try {
    await api.jobUpdate({ id, credentials });
  } catch (error: unknown) {
    return { step: "refused", refusal: refusalOf(error) };
  }
  return restart(api, id);
}
