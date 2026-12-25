// Worded from `data.error.detail`, never from the engine's message (FEATURES §5 "Engine errors").

import { engineData, reasonOf } from "../engine/errors";
import failureDetails from "../jobs/failureDetails.json";

const WORDS: Readonly<Record<string, string>> = failureDetails;

export function failureDetail(error: unknown): string | undefined {
  return engineData(error)?.error?.detail;
}

export function failureWords(error: unknown): string | undefined {
  const detail = failureDetail(error);
  return detail === undefined ? undefined : WORDS[detail];
}

export function failureReason(error: unknown): string {
  return failureWords(error) ?? reasonOf(error);
}
