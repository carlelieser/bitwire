// Torrents while this build has none (FEATURES F-2.10, P-38): the words a
// magnet line or a local `.torrent` file's row shows, and the rows the
// engine's refusal names. The store-contract PR removes it with the gate.

import { engineData } from "../engine/errors";
import type { Entry } from "./model";
import { AddFailure } from "./submit";

/** The row's status. */
export const NOT_AVAILABLE = "Not available";

/** The status's second line; never the engine's own words. */
export const TORRENTS_UNAVAILABLE = "Torrents aren't available in this build yet.";

/** The inputs of the rows the engine refused as torrents, by `data.inputs`; `undefined` for any other refusal. */
export function torrentRows(error: unknown): string[] | undefined {
  const failure = error instanceof AddFailure ? error : undefined;
  const data = engineData(failure?.cause ?? error);
  if (data?.detail !== "torrents_unavailable") {
    return undefined;
  }
  const rows = (data.inputs ?? []).map((index) => failure?.failed[index]);
  return rows.filter((row): row is Entry => row !== undefined).map((row) => row.input);
}
