// A row whose folder and name together are longer than a path may be
// (FEATURES §5 "Add dialog", P-40): the words the window says of it, which
// refusals are of it, and the rows held refused until their name or the
// folder changes.

import { createSignal, untrack } from "solid-js";

import { engineData } from "../engine/errors";
import type { RowPreview } from "../engine/rpc.gen";
import { type Entry, toAdd } from "./model";
import type { NameState } from "./namePreview";

/** The row's status. */
export const PATH_TOO_LONG = "Path too long";

/** The status's second line, and the Folder field's message; never the engine's own words. */
export const PATH_TOO_LONG_REASON = "The folder and name together are too long. Choose a shorter folder or name.";

const ROW = /^inputs\[(\d+)\]$/;

/** Where a refusal of a folder too long names: the row's index in `inputs`, `{}` for the shared folder; `undefined` when it is not of a folder too long. */
export function pathPlace(error: unknown): { entry?: number } | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field !== "directory" || data.size === undefined) {
    return undefined;
  }
  const entry = data.path === undefined ? undefined : ROW.exec(data.path)?.[1];
  return entry === undefined ? {} : { entry: Number(entry) };
}

/** Whether the preview says the add would refuse the row for its path. */
export function isPathRefused(preview: RowPreview | undefined): boolean {
  return preview?.kind === "refused";
}

/** What a row was refused with: its typed name and the dialog's folder. */
interface Held {
  name: string;
  folder: string;
}

/**
 * The rows the engine refused for their path, each as it was then: a row
 * stays refused, and keeps Download disabled, until its name or the folder
 * is edited or the engine answers for it again. An unchecked row is not
 * refused, since the add leaves it out.
 */
export function createPathRefusals(folder: () => string) {
  const [held, setHeld] = createSignal<ReadonlyMap<string, Held>>(new Map());
  const asNow = (entry: Entry): Held => ({ name: entry.name ?? "", folder: folder() });
  const isRefused = (entry: Entry): boolean => {
    const at = held().get(entry.input);
    const now = asNow(entry);
    return at !== undefined && at.name === now.name && at.folder === now.folder && toAdd([entry]).length > 0;
  };
  /** Holds `entry` refused as it is now. */
  const refuse = (entry: Entry) => setHeld((before) => new Map(before).set(entry.input, untrack(() => asNow(entry))));
  /** Takes the preview's answer: the rows it answered are refused as it says; an answer that can't be read lets every row go. */
  const follow = (state: NameState, rowOf: (input: string) => Entry | undefined) => {
    if (state.kind === "waiting") {
      return;
    }
    const next = new Map(state.kind === "known" ? untrack(held) : []);
    if (state.kind === "known") {
      state.previews.forEach((preview, input) => {
        const entry = untrack(() => rowOf(input));
        next.delete(input);
        if (entry !== undefined && isPathRefused(preview)) {
          next.set(input, untrack(() => asNow(entry)));
        }
      });
    }
    setHeld(next);
  };
  return { isRefused, refuse, follow };
}

export type PathRefusals = ReturnType<typeof createPathRefusals>;
