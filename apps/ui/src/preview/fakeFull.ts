import { refused } from "./refusals";

export const FULL_WORD = "data-folder-full";

export const FULL_UNKNOWN_WORD = "data-folder-full-unknown";

const VOLUME = "Macintosh HD";

export function checkDataFolder(texts: readonly unknown[]): void {
  const asked = texts.filter((text): text is string => typeof text === "string" && text.includes(FULL_WORD));
  if (asked.length === 0) {
    return;
  }
  if (asked.some((text) => text.includes(FULL_UNKNOWN_WORD))) {
    throw refused({ kind: "storage", storage: "no_space" }, "the disk where Bitwire keeps its data is full");
  }
  throw refused({ kind: "storage", storage: "no_space", volume: VOLUME }, `${VOLUME}, where Bitwire keeps its data, is full`);
}
