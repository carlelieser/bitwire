// The palette's Downloads group: what the engine finds for the typed text,
// shown only while it answers the text now typed (FEATURES §5 "Command palette").

import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";

import { queryOf } from "../jobs/search";
import type { Item } from "./model";

interface Answer {
  text: string;
  items: readonly Item[];
}

/** The items for `query`, none until the read for exactly this text answers. */
export function createDownloads(query: Accessor<string>, find: (text: string) => Promise<Item[]>): Accessor<readonly Item[]> {
  const [answer, setAnswer] = createSignal<Answer | undefined>(undefined);
  const text = createMemo(() => queryOf(query()));
  createEffect(
    on(text, (current) => {
      if (current !== "") {
        void find(current).then((items) => {
          if (current === text()) {
            setAnswer({ text: current, items });
          }
        });
      }
    }),
  );
  return () => (answer()?.text === text() ? (answer()?.items ?? []) : []);
}
