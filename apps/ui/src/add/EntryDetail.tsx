// The Name and Checksum of the row being looked at (FEATURES §5 "Add dialog").
// With one row they sit apart, Name above Folder and Checksum below Queue
// ("Layout, one URL"); with several, together in the row's detail panel.

import { ChecksumField } from "../checksum/ChecksumField";
import type { AdvancedState } from "./advanced";
import { AdvancedSection } from "./AdvancedSection";
import type { AddForm } from "./form";
import { type Entry, suggestedName } from "./model";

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

export function EntryChecksum(props: EntryFieldProps) {
  return <ChecksumField value={props.entry.checksum ?? ""} onInput={(text) => props.form.setChecksum(props.entry.input, text)} />;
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
