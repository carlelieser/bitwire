// The Name and Checksum of the row being looked at (FEATURES §5 "Add dialog").

import { ChecksumField } from "../checksum/ChecksumField";
import type { AddForm } from "./form";
import { type Entry, suggestedName } from "./model";

export function EntryDetail(props: { form: AddForm; entry: Entry }) {
  return (
    <div class="add-detail" role="group" aria-label={`Name and checksum of ${suggestedName(props.entry)}`}>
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
      <ChecksumField value={props.entry.checksum ?? ""} onInput={(text) => props.form.setChecksum(props.entry.input, text)} />
    </div>
  );
}
