// Saving a sign-in is one action for the person: the credentials go to the
// job, then the job is retried. A refused update retries nothing; a failed
// retry leaves the credentials saved, and only the retry is tried again.

import { engineData, reasonOf } from "../engine/errors";
import type { CredentialsParams, EngineApi } from "../engine/rpc.gen";
import { placeOf, refusalAt, type RequestRefusals } from "../request/refusal";

/** What a refused update says: under the sign-in when it names the credentials, else at the top of the sheet. */
export type SignInRefusal = { refusals: RequestRefusals } | { text: string };

/** Where a save got to: both steps, the update refused, or saved with the download not restarted. */
export type SaveOutcome = { step: "restarted" } | { step: "refused"; refusal: SignInRefusal } | { step: "notRestarted"; reason: string };

const KEYCHAIN_TEXT: Readonly<Record<string, string>> = {
  credentials_unavailable: "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again.",
  credentials_unreadable: "Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read.",
};

/** The window's words for a refused `job.update`: by the place it names (F-5.1 "Advanced"), the keychain's detail, else the engine's reason. */
export function refusalOf(error: unknown): SignInRefusal {
  const place = placeOf(error);
  if (place?.field === "credentials") {
    return { refusals: refusalAt(place) };
  }
  const detail = engineData(error)?.error?.detail;
  return { text: (detail === undefined ? undefined : KEYCHAIN_TEXT[detail]) ?? reasonOf(error) };
}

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
