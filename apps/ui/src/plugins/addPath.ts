// Where the engine's refusal of plugin values in a `job.add` belongs (PLUGINS
// §7.5 "The add dialog"): `data.path` names an entry's `answers` or
// `stepOptions`, or the call's `options.stepOptions`, then maybe the
// extension as `["plugin:<id>/<name>"]`, then maybe the field as `["<id>"]`.

import { engineData } from "../engine/errors";
import { isId } from "./json";
import { extensionOfKey } from "./pluginId";
import { pluginReason } from "./pluginText";

export interface AddPlace {
  /** The entry's index in the call; none for the call's own `options.stepOptions`. */
  entry?: number;
  field: "answers" | "stepOptions";
  /** `plugin:<id>/<name>`; none when the refusal is of the map itself. */
  key?: string;
  /** None when the refusal is of the whole set. */
  fieldId?: string;
}

const PATH = /^(?:inputs\[(0|[1-9]\d{0,5})\]\.(answers|stepOptions)|options\.(stepOptions))(?:\["([^"[\]]+)"\](?:\["([^"[\]]+)"\])?)?$/;

/** The place a path names; any other path is none. */
export function addPlace(path: string): AddPlace | undefined {
  const match = PATH.exec(path);
  if (match === null) {
    return undefined;
  }
  const [, entry, entryField, callField, key, fieldId] = match;
  const isKey = key === undefined || extensionOfKey(key) !== undefined;
  const isField = fieldId === undefined || isId(fieldId);
  if (!isKey || !isField) {
    return undefined;
  }
  const field = (entryField ?? callField) as AddPlace["field"];
  return { ...(entry === undefined ? {} : { entry: Number(entry) }), field, ...(key === undefined ? {} : { key }), ...(fieldId === undefined ? {} : { fieldId }) };
}

/** Writes a place as `data.path` does. */
export function addPath(place: AddPlace): string {
  const map = place.entry === undefined ? `options.${place.field}` : `inputs[${place.entry}].${place.field}`;
  const key = place.key === undefined ? "" : `["${place.key}"]`;
  return `${map}${key}${place.fieldId === undefined ? "" : `["${place.fieldId}"]`}`;
}

/** A refusal of plugin values, with the engine's words cleaned as a plugin's; none for any other refusal. */
export function pluginValueRefusal(error: unknown): (AddPlace & { message: string }) | undefined {
  const data = engineData(error);
  const place = data?.kind === "invalid_input" ? addPlace(data.path ?? "") : undefined;
  return place === undefined ? undefined : { ...place, message: pluginReason(error) };
}
