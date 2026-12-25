// Which palette row is highlighted. Until the person moves it, it is the first
// row that can be chosen; once they have, it is kept by the row's id, so an
// answer that inserts rows above it moves nothing under their key (A-130, P-96).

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
  // Whether the person has moved the highlight since the query last changed. Until they have, it follows the first row that can be chosen, also when a group arrives above it (P-96).
  const [isMoved, setMoved] = createSignal(false);
  const [isHeld, setHeld] = createSignal(false);
  const first = createMemo(() => items()[nextEnabled(items(), -1, 1)]?.id);
  const current = () => (isMoved() ? id() : first());
  const index = createMemo(() => items().findIndex((item) => item.id === current() && item.isDisabled !== true));
  createEffect(() => {
    if (isMoved() && index() < 0) {
      setHeld(true);
      setMoved(false);
    }
  });
  const point = (item: Item) => {
    setId(item.id);
    setMoved(true);
    setHeld(false);
  };
  return {
    index,
    chosen: () => (isHeld() ? undefined : items()[index()]),
    reset: () => {
      setMoved(false);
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
