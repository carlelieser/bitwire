// Saving a sign-in is one action for the person: the credentials go to the
// job, then the job is retried. A refused update retries nothing.

import { reasonOf } from "../engine/errors";
import type { CredentialsParams, EngineApi } from "../engine/rpc.gen";
import { type CredentialRefusal, refusalOf } from "./credentialRefusal";

/** What the retry's own failure says: the credentials are kept, the job is not running. */
const NOT_RETRIED = "Bitwire saved the sign-in but couldn't retry the download. Use Retry to try again.";

/** Sends the credentials and then retries the job; the refusal that stopped it, or `undefined` when both were accepted. */
export async function saveSignIn(api: EngineApi, id: string, credentials: CredentialsParams): Promise<CredentialRefusal | undefined> {
  try {
    await api.jobUpdate({ id, credentials });
  } catch (error: unknown) {
    return refusalOf(error);
  }
  try {
    await api.jobRetry({ ids: [id] });
  } catch (error: unknown) {
    return { text: `${NOT_RETRIED} ${reasonOf(error)}` };
  }
  return undefined;
}
