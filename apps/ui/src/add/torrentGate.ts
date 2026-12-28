// Torrents while this build has none: removed with the gate.

import { engineData } from "../engine/errors";
import { message } from "../i18n";
import type { Entry } from "./model";
import { AddFailure } from "./submit";

export function notAvailable(): string {
  return message("add-not-available");
}

/** Never the engine's own words. */
export function torrentsUnavailable(): string {
  return message("add-torrents-unavailable");
}

export function torrentRows(error: unknown): string[] | undefined {
  const failure = error instanceof AddFailure ? error : undefined;
  const data = engineData(failure?.cause ?? error);
  if (data?.detail !== "torrents_unavailable") {
    return undefined;
  }
  const rows = (data.inputs ?? []).map((index) => failure?.failed[index]);
  return rows.filter((row): row is Entry => row !== undefined).map((row) => row.input);
}
