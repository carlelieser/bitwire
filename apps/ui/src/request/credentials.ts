// How a failure of the credential store reads in the window (FEATURES §5
// "Engine errors"): worded from `data.error.detail`, with the words the job
// list uses for the same failure, never from the engine's message.

import { engineData, reasonOf } from "../engine/errors";
import failureDetails from "../jobs/failureDetails.json";

const WORDS: Readonly<Record<string, string>> = failureDetails;

/** The words for a failure whose detail the window knows, else `undefined` and the caller shows the engine's reason. */
export function failureWords(error: unknown): string | undefined {
  const detail = engineData(error)?.error?.detail;
  return detail === undefined ? undefined : WORDS[detail];
}

/** Why a read of a download's saved options failed: the words for a keychain failure, else the engine's reason. */
export function failureReason(error: unknown): string {
  return failureWords(error) ?? reasonOf(error);
}
