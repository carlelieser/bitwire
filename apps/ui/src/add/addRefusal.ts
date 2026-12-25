// Where the engine's refusal of a `job.add` goes in the dialog (FEATURES §5
// "Add dialog"): under the field of the row `data.path` names, else in the
// alert at the top.

import { CATEGORY_REFUSED, categoryPlace } from "../category/refusal";
import { isOutcomeUnknown, LinkError } from "../engine/errors";
import { sentence, type Words } from "../i18n";
import { typedHeaders } from "../request/model";
import { placeOf, refusalAt, type RequestRefusals } from "../request/refusal";
import { addFailure } from "./addFailure";
import { displayName } from "./model";
import { PATH_TOO_LONG_REASON, pathPlace } from "./pathRefusal";
import { AddFailure } from "./submit";

export interface AddRefusal {
  /** The alert's text, when the refusal belongs to no row. */
  alert?: string;
  /** The row the refusal names, with what to show under its fields. */
  row?: { input: string; refusals: RequestRefusals };
  /** The row whose category the engine refused, which shows it under its Category field. */
  category?: { input: string };
  /** The row whose call alone was larger than one message holds, which says so in its status. */
  tooLarge?: { input: string; text: string };
  /** The row whose folder and name together are too long, which shows it in its status and under the Folder field. */
  path?: { input: string };
  /** The warning's text when the connection closed before the engine answered: the rows may or may not have been added (P-122). */
  unknownOutcome?: Words;
}

/** P-122's words for an add the engine may or may not have made: the one row's name, or how many rows; it can't tell, when no row is known. */
function unknownAdd(failure: AddFailure | undefined): Words {
  const rows = failure?.failed ?? [];
  const only = rows.length === 1 ? rows[0] : undefined;
  if (rows.length === 0) {
    return sentence("engine-unknown-outcome");
  }
  return only === undefined ? sentence("add-unknown-outcome", { count: rows.length }) : sentence("add-unknown-outcome-named", { name: displayName(only) });
}

/** A call too large to send that held one row is that row's; one of several rows goes in the alert. */
function sizeRefusal(failure: AddFailure | undefined, cause: LinkError): AddRefusal {
  const row = failure?.failed.length === 1 ? failure.failed[0] : undefined;
  return row === undefined ? { alert: cause.message } : { tooLarge: { input: row.input, text: cause.message } };
}

/** A refused category: under the field of the row it names, else in the alert. */
function categoryRefusal(place: { entry?: number }, failure: AddFailure | undefined): AddRefusal {
  const row = place.entry === undefined ? undefined : failure?.failed[place.entry];
  return row === undefined ? { alert: CATEGORY_REFUSED } : { category: { input: row.input } };
}

/** A folder too long, alone or with the row's name: at the row it names, else in the alert, in the window's words and never the engine's. */
function pathRefusal(place: { entry?: number }, failure: AddFailure | undefined): AddRefusal {
  const row = place.entry === undefined ? undefined : failure?.failed[place.entry];
  return row === undefined ? { alert: PATH_TOO_LONG_REASON } : { path: { input: row.input } };
}

export function addRefusal(error: unknown): AddRefusal {
  const failure = error instanceof AddFailure ? error : undefined;
  const cause = failure?.cause ?? error;
  if (isOutcomeUnknown(cause)) {
    return { unknownOutcome: unknownAdd(failure) };
  }
  if (cause instanceof LinkError && cause.failure.kind === "tooLarge") {
    return sizeRefusal(failure, cause);
  }
  const categoryAt = categoryPlace(cause);
  if (categoryAt !== undefined) {
    return categoryRefusal(categoryAt, failure);
  }
  const pathAt = pathPlace(cause);
  if (pathAt !== undefined) {
    return pathRefusal(pathAt, failure);
  }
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
