// Where the engine refused a category and what the window says of it
// (FEATURES §5 "Add dialog", "Job editor"). The engine names the field
// (`data.field` is `category`) and where it was given (`data.path`), never
// the id; the sentence is the window's.

import { engineData } from "../engine/errors";

/** Why a refused category cannot be used: the engine knows no category by that id. */
export const CATEGORY_REFUSED = "This category no longer exists. Choose another, or Automatic.";

const PATH = /^(?:inputs\[(\d+)\]\.)?(?:options\.)?category$/;

export interface CategoryPlace {
  /** The index in `job.add`'s `inputs` for an entry's own category; none for the shared one or an update's. */
  entry?: number;
}

/** Where a refused category was given; `undefined` when the refusal is not about a category. */
export function categoryPlace(error: unknown): CategoryPlace | undefined {
  const data = engineData(error);
  if (data?.field !== "category") {
    return undefined;
  }
  const found = data.path === undefined ? null : PATH.exec(data.path);
  const entry = found?.[1];
  return entry === undefined ? {} : { entry: Number(entry) };
}
