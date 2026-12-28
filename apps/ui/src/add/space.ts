import { createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { reasonOf } from "../engine/errors";
import { message } from "../i18n";
import type { EngineApi, FreeSpaceResult, FsFreeSpaceParams } from "../engine/rpc.gen";
import { formatSize, type SizeBase } from "../jobs/format";
import { type Entry, toAdd } from "./model";
import type { Contribution, Sums } from "./tally";

const FOLDER_DELAY_MS = 300;

type Measured = { volume: string; freeBytes: number };

export type SpaceState =
  | { kind: "checking" }
  | { kind: "known"; space: Measured }
  | { kind: "unavailable"; reason?: string };

/** A folder on another machine is never measured, so it shows no figure. */
function answered(space: FreeSpaceResult): SpaceState {
  const { volume, freeBytes } = space;
  return volume === undefined || freeBytes === null ? { kind: "unavailable" } : { kind: "known", space: { volume, freeBytes } };
}

/** `total` counts only rows whose size is known. */
export interface Shortage {
  volume: string;
  total: number;
  free: number;
  hasUnknownSizes: boolean;
}

export function sizeShare(entry: Entry): Contribution {
  if (toAdd([entry]).length === 0) {
    return {};
  }
  const size = entry.status.kind === "ready" ? entry.status.probe.size : undefined;
  return size === undefined ? { unsized: 1 } : { bytes: size };
}

/** Unknown free space warns of nothing. */
export function shortage(sizes: Sums, state: SpaceState): Shortage | undefined {
  const total = sizes.amount("bytes");
  if (state.kind !== "known" || state.space.freeBytes >= total) {
    return undefined;
  }
  return { volume: state.space.volume, total, free: state.space.freeBytes, hasUnknownSizes: sizes.amount("unsized") > 0 };
}

export function shortageText(found: Shortage, base: SizeBase): string {
  const text = message("add-shortage", { volume: found.volume, total: formatSize(found.total, base), free: formatSize(found.free, base) });
  return found.hasUnknownSizes ? `${text} ${message("add-shortage-unknown-sizes")}` : text;
}

const sameQuestion = (before: FsFreeSpaceParams | undefined, after: FsFreeSpaceParams | undefined) => JSON.stringify(before) === JSON.stringify(after);

/**
 * Asks for the volume's room now, then again when the question `params`
 * gives changes (after a pause for typing) or `checked` does; without
 * `checked`, only `params` re-asks. An answer to an earlier question is dropped.
 */
export function createFreeSpace(api: EngineApi, params: () => FsFreeSpaceParams | undefined, checked: () => unknown = () => "") {
  const asked = createMemo(params, undefined, { equals: sameQuestion });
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
      (space) => settle(answered(space)),
      (error: unknown) => settle({ kind: "unavailable", reason: reasonOf(error) }),
    );
  };
  createEffect(() => {
    const question = asked();
    checked();
    clearTimeout(timer);
    timer = setTimeout(() => ask(question), isFirst ? 0 : FOLDER_DELAY_MS);
    isFirst = false;
  });
  onCleanup(() => clearTimeout(timer));
  return state;
}
