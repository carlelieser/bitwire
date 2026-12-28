// A refused update retries nothing; a failed retry leaves the credentials
// saved, and only the retry is tried again.

import { engineData, reasonOf } from "../engine/errors";
import { message } from "../i18n";
import type { CredentialsParams, EngineApi } from "../engine/rpc.gen";
import { placeOf, refusalAt, type RequestRefusals } from "../request/refusal";

export type SignInRefusal = { refusals: RequestRefusals } | { text: string };

export type SaveOutcome = { step: "restarted" } | { step: "refused"; refusal: SignInRefusal } | { step: "notRestarted"; reason: string };

const KEYCHAIN_IDS: Readonly<Record<string, string>> = {
  credentials_unavailable: "signin-keychain-unavailable",
  credentials_unreadable: "signin-keychain-unreadable",
};

export function refusalOf(error: unknown): SignInRefusal {
  const place = placeOf(error);
  if (place?.field === "credentials") {
    return { refusals: refusalAt(place) };
  }
  const detail = engineData(error)?.error?.detail;
  const id = detail === undefined ? undefined : KEYCHAIN_IDS[detail];
  return { text: id === undefined ? reasonOf(error) : message(id) };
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
