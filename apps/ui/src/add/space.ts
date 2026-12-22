// Whether the folder's volume has room for what is checked (FEATURES §5
// "Add dialog", "Not enough disk space").

import { createEffect, createSignal, onCleanup } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi, FreeSpaceResult, FsFreeSpaceParams } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "../jobs/format";
import { type Entry, toAdd } from "./model";

/** Typing in the folder field settles this long before the dialog asks again. */
const FOLDER_DELAY_MS = 300;

/** What the engine said about the volume, or why it said nothing. */
export type SpaceState =
  | { kind: "checking" }
  | { kind: "known"; space: FreeSpaceResult }
  | { kind: "unavailable"; reason?: string };

/** The warning's facts; `total` counts only rows whose size is known. */
export interface Shortage {
  volume: string;
  total: number;
  free: number;
  hasUnknownSizes: boolean;
}

/** Set when the volume has less free space than the checked rows add up to; unknown free space warns of nothing. */
export function shortage(entries: readonly Entry[], state: SpaceState): Shortage | undefined {
  if (state.kind !== "known") {
    return undefined;
  }
  const sizes = toAdd(entries).map((entry) => (entry.status.kind === "ready" ? entry.status.probe.size : undefined));
  const total = sizes.reduce<number>((sum, size) => sum + (size ?? 0), 0);
  if (state.space.freeBytes >= total) {
    return undefined;
  }
  return { volume: state.space.volume, total, free: state.space.freeBytes, hasUnknownSizes: sizes.some((size) => size === undefined) };
}

export function shortageText(found: Shortage, base: SizeBase): string {
  const text = `Not enough space on ${found.volume}. Needs ${formatSize(found.total, base)}, ${formatSize(found.free, base)} free.`;
  return found.hasUnknownSizes ? `${text} Some sizes are unknown.` : text;
}

/**
 * Asks for the volume's room now, then again when `params` changes (after a
 * pause for typing) or `checked` does; without `checked`, only `params` re-asks. An answer to an earlier question is dropped.
 */
export function createFreeSpace(api: EngineApi, params: () => FsFreeSpaceParams | undefined, checked: () => string = () => "") {
  const [state, setState] = createSignal<SpaceState>({ kind: "checking" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest = 0;
  let isFirst = true;
  const ask = (question: FsFreeSpaceParams | undefined) => {
    latest += 1;
    const ticket = latest;
    if (question === undefined) {
      setState({ kind: "unavailable" });
      return;
    }
    const settle = (next: SpaceState) => {
      if (ticket === latest) {
        setState(next);
      }
    };
    api.fsFreeSpace(question).then(
      (space) => settle({ kind: "known", space }),
      (error: unknown) => settle({ kind: "unavailable", reason: reasonOf(error) }),
    );
  };
  createEffect(() => {
    const question = params();
    checked();
    clearTimeout(timer);
    timer = setTimeout(() => ask(question), isFirst ? 0 : FOLDER_DELAY_MS);
    isFirst = false;
  });
  onCleanup(() => clearTimeout(timer));
  return state;
}
