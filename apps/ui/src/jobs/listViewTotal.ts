// The count beside the view's name while a search or filters narrow the
// list: the engine's, read as the matches are, so the title's two numbers
// come from one source (FEATURES §5 "Job list").

import { type Accessor, createEffect, createSignal, on } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import type { View } from "../sidebar/views";
import { listQuery } from "./listQuery";
import { readTotal } from "./listRead";

export interface ViewTotalInput {
  view: Accessor<View>;
  /** A search or filters narrow the list. */
  isActive: Accessor<boolean>;
  /** How many jobs the narrowed list holds; each new count reads the view's again. */
  matches: Accessor<number | undefined>;
  isDimmed: () => boolean;
}

/** How many jobs the view holds, `undefined` while not narrowed or not yet read. */
export function createViewTotal(api: EngineApi, input: ViewTotalInput): Accessor<number | undefined> {
  const [total, setTotal] = createSignal<number | undefined>(undefined);
  let asked = 0;
  createEffect(
    on([input.view, input.isActive, input.matches], ([view, isActive, matches]) => {
      asked += 1;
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
