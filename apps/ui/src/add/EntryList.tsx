import { createSelector, For, Show } from "solid-js";

import type { SizeBase } from "../jobs/format";
import { EntryRow } from "./EntryRow";
import type { AddForm } from "./form";
import { displayName } from "./model";
import { type NameState, previewOf } from "./namePreview";
import { clashLine } from "./nameClash";

/** One row per entry: checkbox, name, size, type, status (FEATURES §5 "Add dialog"). */
export function EntryList(props: { form: AddForm; sizeBase: SizeBase; names?: (() => NameState) | undefined }) {
  const isSelected = createSelector(() => props.form.selected()?.input);
  return (
    <>
      <div class="add-entries" role="list" aria-label="Downloads to add">
        <For each={props.form.order()}>
          {(input) => <Show when={props.form.row(input)}>{(entry) => <EntryRow entry={entry()} form={props.form} sizeBase={props.sizeBase} names={props.names} isSelected={isSelected(input)} />}</Show>}
        </For>
      </div>
      <ClashAnnouncement form={props.form} names={props.names} />
    </>
  );
}

/** Read aloud, never drawn: the name line of the row being edited, once the engine has answered for it; the other rows' lines stay quiet. */
function ClashAnnouncement(props: { form: AddForm; names: (() => NameState) | undefined }) {
  const text = () => {
    const entry = props.form.selected();
    if (entry === undefined || props.names === undefined) {
      return "";
    }
    const line = clashLine(previewOf(props.names(), entry.input));
    return line === undefined ? "" : `${displayName(entry)}: ${line.text}`;
  };
  return (
    <div class="add-clash-announcement" role="status" aria-live="polite">
      {text()}
    </div>
  );
}
