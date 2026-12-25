import { message } from "../i18n";
import { engineData, reasonOf, withoutStop } from "./errors";

/** No closing period: it goes inside a sentence. Without a volume, the engine's own reason names the disk. */
export function fullReason(error: unknown): string | undefined {
  const data = engineData(error);
  if (data?.kind !== "storage" || data.storage !== "no_space") {
    return undefined;
  }
  return data.volume === undefined ? withoutStop(reasonOf(error)) : message("engine-data-folder-full", { volume: data.volume });
}

export function fullSentence(id: string, error: unknown): string | undefined {
  const reason = fullReason(error);
  return reason === undefined ? undefined : message(id, { reason });
}
