// The Name and Checksum of the row being looked at (FEATURES §5 "Add dialog").
// With one row they sit apart, Name above Folder and Checksum below Queue
// ("Layout, one URL"); with several, together in the row's detail panel.

import { Show } from "solid-js";

import { ChecksumField } from "../checksum/ChecksumField";
import { publishedLabel } from "../checksum/published";
import { Button } from "../components";
import type { AdvancedState } from "./advanced";
import { AdvancedSection } from "./AdvancedSection";
import type { AddForm } from "./form";
import { canUsePublished, type Entry, isPublishedInUse, publishedChecksum, suggestedName } from "./model";

interface EntryFieldProps {
  form: AddForm;
  entry: Entry;
}

export function EntryName(props: EntryFieldProps) {
  return (
    <div class="bw-field">
      <label for="add-name">Name</label>
      <input
        id="add-name"
        class="bw-input"
        spellcheck={false}
        placeholder={suggestedName(props.entry)}
        value={props.entry.name ?? ""}
        onInput={(event) => props.form.setName(props.entry.input, event.currentTarget.value)}
      />
    </div>
  );
}

/** With a checksum published next to the URL, **Use published checksum** fills the empty field with it (FEATURES F-4.1). */
export function EntryChecksum(props: EntryFieldProps) {
  let field: HTMLInputElement | undefined;
  const published = () => publishedChecksum(props.entry);
  const inUse = () => isPublishedInUse(props.entry);
  const origin = () => {
    const found = published();
    return found !== undefined && inUse() ? publishedLabel(found) : undefined;
  };
  const offer = (
    <Show when={canUsePublished(props.entry)}>
      <Button
        onClick={() => {
          props.form.usePublished(props.entry.input);
          // The button goes once used; focus stays in the dialog, on what it filled.
          field?.focus();
        }}
      >
        Use published checksum
      </Button>
    </Show>
  );
  return (
    <ChecksumField
      value={props.entry.checksum ?? ""}
      origin={origin()}
      action={offer}
      inputRef={(input) => (field = input)}
      onInput={(text) => props.form.setChecksum(props.entry.input, text)}
    />
  );
}

export function EntryAdvanced(props: EntryFieldProps & { state: AdvancedState; fallback: number | undefined }) {
  return <AdvancedSection form={props.form} entry={props.entry} state={props.state} fallback={props.fallback} />;
}

export function EntryDetail(props: EntryFieldProps & { state: AdvancedState; fallback: number | undefined }) {
  return (
    <div class="add-detail" role="group" aria-label={`Name and checksum of ${suggestedName(props.entry)}`}>
      <EntryName form={props.form} entry={props.entry} />
      <EntryChecksum form={props.form} entry={props.entry} />
      <EntryAdvanced {...props} />
    </div>
  );
}
