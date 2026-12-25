import { type Accessor, type JSX, Show } from "solid-js";

import type { Entry } from "./model";

export interface PerRowProps {
  entry: Entry | undefined;
  children: (entry: Accessor<Entry>) => JSX.Element;
}

/** Rebuilt when the row changes, so a field's own state (a shown secret) does not carry to another row. */
export function PerRow(props: PerRowProps) {
  return (
    <Show when={props.entry?.input} keyed>
      {(_input) => <Show when={props.entry}>{(entry) => props.children(entry)}</Show>}
    </Show>
  );
}
