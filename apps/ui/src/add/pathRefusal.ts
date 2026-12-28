import { createSignal, untrack } from "solid-js";

import { engineData } from "../engine/errors";
import { message } from "../i18n";
import type { RowPreview } from "../engine/rpc.gen";
import { type Entry, toAdd } from "./model";
import type { NameState } from "./namePreview";

export function pathTooLong(): string {
  return message("add-path-too-long");
}

/** Never the engine's own words. */
export function pathTooLongReason(): string {
  return message("add-path-too-long-reason");
}

const ROW = /^inputs\[(\d+)\]$/;

export function pathPlace(error: unknown): { entry?: number } | undefined {
  const data = engineData(error);
  if (data?.kind !== "invalid_input" || data.field !== "directory" || data.size === undefined) {
    return undefined;
  }
  const entry = data.path === undefined ? undefined : ROW.exec(data.path)?.[1];
  return entry === undefined ? {} : { entry: Number(entry) };
}

export function isPathRefused(preview: RowPreview | undefined): boolean {
  return preview?.kind === "refused";
}

interface Held {
  name: string;
  folder: string;
}

/** A row stays refused, and keeps Download disabled, until its name or the folder is edited or the engine answers again. */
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
