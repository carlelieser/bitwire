// The palette's Downloads group: what the engine finds for the typed text,
// read once typing has paused and shown only while it answers the text now
// typed (FEATURES §5 "Command palette").

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { Pause } from "../jobs/pause";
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
  const read = (current: string) =>
    void find(current).then((items) => {
      if (current === text()) {
        setAnswer({ text: current, items });
      }
    });
  const pause = new Pause(() => read(text()));
  onCleanup(() => pause.cancel());
  createEffect(on(text, (current) => (current === "" ? pause.cancel() : pause.restart())));
  return () => (answer()?.text === text() ? (answer()?.items ?? []) : []);
}
