// Where the engine's refusal of a `job.add` goes in the dialog (FEATURES §5
// "Add dialog"): under the field of the row `data.path` names, else in the
// alert at the top.

import { typedHeaders } from "../request/model";
import { placeOf, refusalAt, type RequestRefusals } from "../request/refusal";
import { addFailure } from "./addFailure";
import { AddFailure } from "./model";

export interface AddRefusal {
  /** The alert's text, when the refusal belongs to no row. */
  alert?: string;
  /** The row the refusal names, with what to show under its fields. */
  row?: { input: string; refusals: RequestRefusals };
}

export function addRefusal(error: unknown): AddRefusal {
  const failure = error instanceof AddFailure ? error : undefined;
  const cause = failure?.cause ?? error;
  const place = placeOf(cause);
  if (place === undefined) {
    return { alert: addFailure(cause) };
  }
  const row = place.scope === "entry" && place.entry !== undefined ? failure?.failed[place.entry] : undefined;
  if (row === undefined) {
    return { alert: refusalAt(place)[place.field]?.text ?? addFailure(cause) };
  }
  return { row: { input: row.input, refusals: refusalAt(place, typedHeaders(row.request)) } };
}
