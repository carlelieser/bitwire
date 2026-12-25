// A refused update retries nothing; a failed retry leaves the credentials
// saved, and only the retry is tried again.

import { engineData, reasonOf } from "../engine/errors";
import type { CredentialsParams, EngineApi } from "../engine/rpc.gen";
import { placeOf, refusalAt, type RequestRefusals } from "../request/refusal";

export type SignInRefusal = { refusals: RequestRefusals } | { text: string };

export type SaveOutcome = { step: "restarted" } | { step: "refused"; refusal: SignInRefusal } | { step: "notRestarted"; reason: string };

const KEYCHAIN_TEXT: Readonly<Record<string, string>> = {
  credentials_unavailable: "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again.",
  credentials_unreadable: "Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read.",
};

export function refusalOf(error: unknown): SignInRefusal {
  const place = placeOf(error);
  if (place?.field === "credentials") {
    return { refusals: refusalAt(place) };
  }
  const detail = engineData(error)?.error?.detail;
  return { text: (detail === undefined ? undefined : KEYCHAIN_TEXT[detail]) ?? reasonOf(error) };
}

export async function restart(api: EngineApi, id: string): Promise<SaveOutcome> {
  try {
    await api.jobRetry({ ids: [id] });
  } catch (error: unknown) {
    return { step: "notRestarted", reason: reasonOf(error) };
  }
  return { step: "restarted" };
}

export async function saveSignIn(api: EngineApi, id: string, credentials: CredentialsParams): Promise<SaveOutcome> {
  try {
    await api.jobUpdate({ id, credentials });
  } catch (error: unknown) {
    return { step: "refused", refusal: refusalOf(error) };
  }
  return restart(api, id);
}
