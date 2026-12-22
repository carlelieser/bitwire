// The count beside the view's name while a search or filters narrow the
// list: the engine's, read each time the matches' count is, so the title's
// two numbers come from one source and change for the same events
// (FEATURES §5 "Job list").

import { type Accessor, createEffect, createSignal, on } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import type { View } from "../sidebar/views";
import { listQuery } from "./listQuery";
import { readTotal } from "./listRead";

export interface ViewTotalInput {
  view: Accessor<View>;
  /** A search or filters narrow the list. */
  isActive: Accessor<boolean>;
  /** How many jobs the narrowed list holds; `undefined` until read. */
  matches: () => number | undefined;
  /** Bumps each time the engine gives the narrowed list's count: its first page and each check of what events touched; each reads the view's again. */
  reads: Accessor<number>;
  isDimmed: () => boolean;
}

/** How many jobs the view holds, `undefined` while not narrowed or not yet read. */
export function createViewTotal(api: EngineApi, input: ViewTotalInput): Accessor<number | undefined> {
  const [total, setTotal] = createSignal<number | undefined>(undefined);
  let asked = 0;
  createEffect(
    on([input.view, input.isActive, input.reads], ([view, isActive]) => {
      asked += 1;
      const matches = input.matches();
      const params = listQuery(null, { view, filters: {}, query: "", sort: null }).params;
      if (!isActive || matches === undefined || params === null || input.isDimmed()) {
        return isActive ? undefined : setTotal(undefined);
      }
      const mine = asked;
      readTotal(api, params).then(
        (count) => mine === asked && setTotal(count),
        () => mine === asked && setTotal(undefined),
      );
    }),
  );
  return total;
}
