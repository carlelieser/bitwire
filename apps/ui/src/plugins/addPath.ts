// Where the engine's refusal of a row's plugin values belongs (PLUGINS §7.5
// "The add dialog"): `data.path` names the entry, the section, and maybe the
// field, as `inputs[N].answers["<plugin id>"]["<field id>"]` or
// `inputs[N].stepOptions["plugin:<id>/<name>"]["<field id>"]`.

import { engineData } from "../engine/errors";
import { isId } from "./json";
import { pluginReason } from "./pluginText";

export interface AddPlace {
  /** The entry's index in the call. */
  entry: number;
  field: "answers" | "stepOptions";
  /** The plugin id for answers; the step's name for options. */
  key: string;
  /** None when the refusal is of the whole set. */
  fieldId?: string;
}

const PATH = /^inputs\[(0|[1-9]\d{0,5})\]\.(answers|stepOptions)\["([^"[\]]+)"\](?:\["([^"[\]]+)"\])?$/;

function isStep(key: string): boolean {
  const [plugin, name, ...rest] = key.startsWith("plugin:") ? key.slice("plugin:".length).split("/") : [];
  return rest.length === 0 && isId(plugin) && isId(name);
}

/** The place a path names; any other path is none. */
export function addPlace(path: string): AddPlace | undefined {
  const match = PATH.exec(path);
  if (match === null) {
    return undefined;
  }
  const [, entry = "", field, key = "", fieldId] = match;
  const isKey = field === "answers" ? isId(key) : isStep(key);
  const isField = fieldId === undefined || isId(fieldId);
  if (!isKey || !isField) {
    return undefined;
  }
  return { entry: Number(entry), field: field as AddPlace["field"], key, ...(fieldId === undefined ? {} : { fieldId }) };
}

/** A refusal of plugin values, with the engine's words cleaned as a plugin's; none for any other refusal. */
export function pluginValueRefusal(error: unknown): (AddPlace & { message: string }) | undefined {
  const data = engineData(error);
  const place = data?.kind === "invalid_input" ? addPlace(data.path ?? "") : undefined;
  return place === undefined ? undefined : { ...place, message: pluginReason(error) };
}
