// Torrents while this build has none: removed with the gate.

import { engineData } from "../engine/errors";
import type { Entry } from "./model";
import { AddFailure } from "./submit";

export const NOT_AVAILABLE = "Not available";

/** Never the engine's own words. */
export const TORRENTS_UNAVAILABLE = "Torrents aren't available in this build yet.";

export function torrentRows(error: unknown): string[] | undefined {
  const failure = error instanceof AddFailure ? error : undefined;
  const data = engineData(failure?.cause ?? error);
  if (data?.detail !== "torrents_unavailable") {
    return undefined;
  }
  const rows = (data.inputs ?? []).map((index) => failure?.failed[index]);
  return rows.filter((row): row is Entry => row !== undefined).map((row) => row.input);
}
