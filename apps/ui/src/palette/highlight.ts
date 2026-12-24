// Which palette row is highlighted. It is kept by the row's id, so an answer
// that inserts rows above it moves nothing under the person's key (A-130).

import { type Accessor, createEffect, createMemo, createSignal } from "solid-js";

import { type Item, nextEnabled } from "./model";

export interface Highlight {
  /** The index of the highlighted row; -1 when there are no rows to choose. */
  index: Accessor<number>;
  /** The highlighted row, or `undefined` while Enter must do nothing: the row the person chose vanished and no key has moved the highlight since. */
  chosen: Accessor<Item | undefined>;
  /** A new query: the first row, which Enter runs. */
  reset: () => void;
  step: (step: 1 | -1) => void;
  point: (item: Item) => void;
}

export function createHighlight(items: Accessor<readonly Item[]>): Highlight {
  const [id, setId] = createSignal<string | undefined>(undefined);
  const [isHeld, setHeld] = createSignal(false);
  const index = createMemo(() => items().findIndex((item) => item.id === id() && item.isDisabled !== true));
  createEffect(() => {
    if (index() < 0) {
      setHeld(id() !== undefined);
      setId(items()[nextEnabled(items(), -1, 1)]?.id);
    }
  });
  const point = (item: Item) => {
    setId(item.id);
    setHeld(false);
  };
  return {
    index,
    chosen: () => (isHeld() ? undefined : items()[index()]),
    reset: () => {
      setId(undefined);
      setHeld(false);
    },
    step: (step) => {
      const next = items()[nextEnabled(items(), index(), step)];
      if (next !== undefined) {
        point(next);
      }
    },
    point,
  };
}
